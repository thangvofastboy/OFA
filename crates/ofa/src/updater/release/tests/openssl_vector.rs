use super::*;

// Releases are signed by `openssl pkeyutl -sign -rawin` (scripts/update-manifest.py),
// not by ed25519-dalek, so a signature from that signer pins verification across
// library upgrades. The message is not JSON: a signature that verifies then fails
// manifest parsing, which separates the two checks.
const MESSAGE: &[u8] = b"ofa updater ed25519 vector";
const PUBLIC: &str = "dd5290b48278d4f45748977300d626ba54a01a035af6ddabee960d6e97c7dc94";
const SIGNATURE: &str = "9abd36e1d05b439b939064a5f2a326a69b2dc983f6caf3e05edb295b6ceeb99d\
                         d62b1acc75b64095d79ea48e54bc2262ff8a2d37b4c9bef5ea60aa22e5662e0d";

fn signature() -> anyhow::Result<Vec<u8>> {
    (0..SIGNATURE.len())
        .step_by(2)
        .map(|at| Ok(u8::from_str_radix(&SIGNATURE[at..at + 2], 16)?))
        .collect()
}

#[test]
fn openssl_signatures_verify() -> anyhow::Result<()> {
    let signature = signature()?;
    assert!(matches!(
        verify_manifest(MESSAGE, &signature, PUBLIC, "20260920.2"),
        Err(Error::ManifestJson(_))
    ));
    let mut tampered = signature;
    tampered[0] ^= 1;
    assert!(matches!(
        verify_manifest(MESSAGE, &tampered, PUBLIC, "20260920.2"),
        Err(Error::Signature(_))
    ));
    Ok(())
}
