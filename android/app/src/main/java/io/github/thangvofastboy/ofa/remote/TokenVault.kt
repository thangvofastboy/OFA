package io.github.thangvofastboy.ofa.remote

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import java.security.KeyStore
import java.util.Base64
import javax.crypto.AEADBadTagException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** The IV length Android Keystore gives AES-GCM, in bytes. */
private const val IV_BYTES = 12

/** The GCM tag length, in bytes; a sealed token is at least this long after its IV. */
private const val TAG_BYTES = 16

/** [Server.token] when this phone can no longer open the stored token: the computer must be paired again. */
internal const val LOST_TOKEN = ""

/** [Server.token] while Keystore cannot open the stored token right now; a later read may. Never a real token. */
internal const val UNAVAILABLE_TOKEN = "\u0000"

/** The [ApiError] code [Api] gives a lost token, with status 401. */
internal const val TOKEN_LOST = "token_lost"

/** The [ApiError] code [Api] gives an unavailable token, with status 503: retry, never pair again. */
internal const val VAULT_UNAVAILABLE = "vault_unavailable"

/** `iv || ciphertext` as one base64 string; null when the IV is not the expected length. */
internal fun sealedText(iv: ByteArray, ciphertext: ByteArray): String? =
    if (iv.size != IV_BYTES || ciphertext.size < TAG_BYTES) null
    else Base64.getEncoder().encodeToString(iv + ciphertext)

/** The IV and ciphertext of [sealedText]'s output; null for anything malformed. */
internal fun parseSealed(text: String): Pair<ByteArray, ByteArray>? {
    val bytes = try {
        Base64.getDecoder().decode(text)
    } catch (_: IllegalArgumentException) {
        return null
    }
    if (bytes.size < IV_BYTES + TAG_BYTES) return null
    return bytes.copyOfRange(0, IV_BYTES) to bytes.copyOfRange(IV_BYTES, bytes.size)
}

/** What opening a sealed token gave. */
internal sealed interface Opened {
    data class Token(val value: String) : Opened

    /** It will never open: no key, a key Keystore invalidated, or a blob that fails its tag. */
    data object Lost : Opened

    /** Keystore failed in some other way, which may pass. */
    data object Unavailable : Opened
}

/** One pairing's token as stored: plaintext from an older build, sealed, or both mid-migration. */
internal data class StoredToken(val plain: String?, val sealed: String?)

/** One pairing's token as read from disk. */
internal sealed interface TokenRead {
    /**
     * `token` is usable. `sealed`, when set, is what the entry should end up holding alone
     * ([migrationSteps]).
     */
    data class Ready(val token: String, val sealed: String? = null) : TokenRead

    /** The sealed token will never open: the computer must be paired again. */
    data object Lost : TokenRead

    /** The sealed token cannot be opened now; the entry stays as it is for a later read. */
    data object Unavailable : TokenRead

    /** No token at all: not a pairing. */
    data object Missing : TokenRead
}

/**
 * What a stored token comes to. A sealed token that opens wins; plaintext is moved to a sealed
 * form only once that form opens back to it, and kept as it is when sealing fails, so a broken
 * Keystore never costs a pairing.
 */
internal fun readToken(stored: StoredToken, open: (String) -> Opened, seal: (String) -> String?): TokenRead {
    val plain = stored.plain
    val opened = stored.sealed?.let(open)
    if (opened is Opened.Token) return TokenRead.Ready(opened.value, stored.sealed.takeIf { plain != null })
    if (plain == null) {
        return when (opened) {
            null -> TokenRead.Missing
            Opened.Unavailable -> TokenRead.Unavailable
            else -> TokenRead.Lost
        }
    }
    // While Keystore fails, the plaintext is used as it is and nothing is written.
    if (opened == Opened.Unavailable) return TokenRead.Ready(plain)
    val moved = seal(plain)?.takeIf { open(it) == Opened.Token(plain) }
    return TokenRead.Ready(plain, moved)
}

/**
 * What a stored token comes to without asking Keystore, for a reader that only shows names: a
 * sealed token stays unopened, which [UNAVAILABLE_TOKEN] stands for, so an [Api] made from it
 * refuses without sending. Plaintext from an older build is used as it is; nothing is migrated.
 */
internal fun readUnopened(stored: StoredToken): TokenRead = when {
    stored.sealed != null -> TokenRead.Unavailable
    stored.plain != null -> TokenRead.Ready(stored.plain)
    else -> TokenRead.Missing
}

/**
 * The two writes that move a plaintext token to `sealed`, each committed before the next: the
 * sealed form beside the plaintext, then the sealed form alone. A crash between them leaves both,
 * which [readToken] reads as the sealed one.
 */
internal fun migrationSteps(stored: StoredToken, sealed: String): List<StoredToken> =
    listOf(StoredToken(stored.plain, sealed), StoredToken(null, sealed))

/**
 * The stored form of `token` when saved. A token unchanged since it was read keeps `earlier`, so a
 * lost or unavailable one stays on disk as it was; a new one is sealed, or kept in plain text when
 * sealing fails, to be sealed on a later read.
 */
internal fun storedToken(token: String, earlier: Pair<String, StoredToken>?, seal: (String) -> String?): StoredToken {
    if (earlier != null && earlier.first == token) return earlier.second
    return seal(token)?.let { StoredToken(null, it) } ?: StoredToken(token, null)
}

/**
 * Device tokens sealed with an AES-256-GCM key in Android Keystore, bound to their computer's
 * origin as associated data, so a blob moved to another entry does not open. The key never leaves
 * the Keystore. It needs no user authentication and no unlocked device, because the watcher polls
 * with the phone locked; it lives in the app's Keystore namespace only, so a restore elsewhere
 * cannot open what it sealed. Only a key Keystore reports permanently invalidated is replaced, and
 * only when sealing.
 */
internal object TokenVault {
    private const val ALIAS = "ofa-device-tokens"
    private const val PROVIDER = "AndroidKeyStore"
    private const val TRANSFORM = "AES/GCM/NoPadding"

    /** `token` sealed for the computer at `origin`; null when Keystore cannot seal now. */
    fun seal(origin: String, token: String): String? = try {
        sealWithKey(origin, token)
    } catch (_: KeyPermanentlyInvalidatedException) {
        // Nothing the dead key sealed opens any more, so replacing it loses nothing.
        try {
            dropKey()
            sealWithKey(origin, token)
        } catch (_: Exception) {
            null
        }
    } catch (_: Exception) {
        null
    }

    fun open(origin: String, text: String): Opened = try {
        val (iv, ciphertext) = parseSealed(text) ?: return Opened.Lost
        // Opening never creates a key: a sealed token without one is lost, not a reason for a new key.
        val key = key(create = false) ?: return Opened.Lost
        val cipher = Cipher.getInstance(TRANSFORM)
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_BYTES * 8, iv))
        cipher.updateAAD(origin.toByteArray())
        Opened.Token(String(cipher.doFinal(ciphertext)))
    } catch (_: AEADBadTagException) {
        Opened.Lost
    } catch (_: KeyPermanentlyInvalidatedException) {
        Opened.Lost
    } catch (_: Exception) {
        Opened.Unavailable
    }

    private fun sealWithKey(origin: String, token: String): String? {
        val cipher = Cipher.getInstance(TRANSFORM)
        cipher.init(Cipher.ENCRYPT_MODE, key(create = true) ?: return null)
        cipher.updateAAD(origin.toByteArray())
        return sealedText(cipher.iv, cipher.doFinal(token.toByteArray()))
    }

    @Synchronized
    private fun dropKey() {
        KeyStore.getInstance(PROVIDER).apply { load(null) }.deleteEntry(ALIAS)
    }

    /**
     * The key; null only when the alias is cleanly absent and `create` is off. A Keystore that
     * throws gives no key rather than a new one, which would leave every sealed token unopenable.
     */
    @Synchronized
    private fun key(create: Boolean): SecretKey? {
        val store = KeyStore.getInstance(PROVIDER).apply { load(null) }
        if (store.containsAlias(ALIAS)) return store.getKey(ALIAS, null) as SecretKey
        if (!create) return null
        val spec = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, PROVIDER).apply { init(spec) }.generateKey()
    }
}
