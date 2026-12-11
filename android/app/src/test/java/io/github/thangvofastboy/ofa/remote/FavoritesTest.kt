package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FavoritesTest {
    @Test
    fun pinFavoritesPlacesStarredFirstPreservingRelativeOrder() {
        val items = listOf("a", "b", "c", "d", "e")
        val pinned = setOf("b", "d")
        assertEquals(listOf("b", "d", "a", "c", "e"), pinFavorites(items) { it in pinned })
    }

    @Test
    fun favoriteKeyScopingIncludesOriginAndPane() {
        assertEquals("http://100.1.2.3:7878|pane-1", favoriteKey("http://100.1.2.3:7878", "pane-1"))
    }

    @Test
    fun effectiveFavoriteAppliesPendingOverlayThenServerAndLocalFallback() {
        val origin = "https://host-1:7878"
        val key = favoriteKey(origin, "p1")

        // Pending false overrides server true and local true
        assertFalse(
            effectiveFavorite(
                origin = origin,
                paneId = "p1",
                serverFavorite = true,
                localPinned = setOf(key),
                pending = mapOf(key to false),
            ),
        )
        // Server true wins even with no pending and empty local fallback
        assertTrue(
            effectiveFavorite(
                origin = origin,
                paneId = "p1",
                serverFavorite = true,
                localPinned = emptySet(),
                pending = emptyMap(),
            ),
        )
        // Local fallback applies when older server does not send favorite=true
        assertTrue(
            effectiveFavorite(
                origin = origin,
                paneId = "p1",
                serverFavorite = false,
                localPinned = setOf(key),
                pending = emptyMap(),
            ),
        )
    }
}
