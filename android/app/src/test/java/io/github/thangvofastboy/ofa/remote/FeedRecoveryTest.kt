package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

class FeedRecoveryTest {
    @Test
    fun aServerErrorIsRetriedQuietlyLikeADroppedConnection() {
        assertEquals(FeedFailure.Transient, feedFailure(IOException("reset")))
        assertEquals(FeedFailure.Transient, feedFailure(ApiError(500, null, "oops")))
        assertEquals(FeedFailure.Transient, feedFailure(ApiError(503, "busy", "busy")))
        assertEquals(FeedFailure.Transient, feedFailure(ApiError(504, "unavailable", "slow")))
        assertEquals(FeedFailure.SignedOut, feedFailure(ApiError(401, null, "unpaired")))
        assertEquals(FeedFailure.Legacy, feedFailure(ApiError(404, null, "old OFA")))
        assertEquals(FeedFailure.Shown, feedFailure(ApiError(403, "terminal_secret", "secret")))
        assertEquals(FeedFailure.Shown, feedFailure(ApiError(429, "locked", "later")))
    }

    @Test
    fun aCleanEndReconnectsAtOnceUnlessTheFeedEndedAlmostAtOnce() {
        assertEquals(0L, cleanEndDelayMs(600_000))
        assertEquals(0L, cleanEndDelayMs(LASTED_MS))
        assertEquals(RECONNECT_MS, cleanEndDelayMs(LASTED_MS - 1))
        assertEquals(RECONNECT_MS, cleanEndDelayMs(0))
    }

    @Test
    fun theNotAnsweringBannerWaitsOutABlip() {
        assertFalse(bannerDue(null, 10_000))
        assertFalse(bannerDue(1_000, 1_000 + UNAVAILABLE_GRACE_MS - 1))
        assertTrue(bannerDue(1_000, 1_000 + UNAVAILABLE_GRACE_MS))
    }

    @Test
    fun theFirstNetworkAndItsLinkReportRestartNothing() {
        val changes = NetworkChanges(hadNetwork = true)
        assertFalse(changes.available(1))
        assertFalse(changes.linkChanged(1, "wlan0", setOf("10.0.0.5")))
        assertFalse(changes.linkChanged(1, "wlan0", setOf("10.0.0.5")))
        // A bare onAvailable of the network in use, with no loss, leaves a healthy feed alone.
        assertFalse(changes.available(1))
    }

    @Test
    fun aLossThenReturnRestartsTheFeed() {
        val changes = NetworkChanges(hadNetwork = true)
        changes.available(1)
        changes.lost()
        assertTrue(changes.available(1))
        assertFalse(changes.available(1))
    }

    @Test
    fun startingWithoutANetworkRestartsWhenOneArrives() {
        assertTrue(NetworkChanges(hadNetwork = false).available(1))
    }

    @Test
    fun aHandoverToAnotherNetworkRestartsWithoutALoss() {
        val changes = NetworkChanges(hadNetwork = true)
        changes.available(1)
        changes.linkChanged(1, "wlan0", setOf("10.0.0.5"))
        assertTrue(changes.available(2))
        // The new network's first link report is its baseline.
        assertFalse(changes.linkChanged(2, "rmnet0", setOf("100.70.1.2")))
    }

    @Test
    fun aLostAddressOrNewInterfaceRestartsButAnAddedAddressDoesNot() {
        val changes = NetworkChanges(hadNetwork = true)
        changes.available(1)
        changes.linkChanged(1, "wlan0", setOf("10.0.0.5"))
        // IPv6 arriving after the Wi-Fi join keeps the address the feed uses.
        assertFalse(changes.linkChanged(1, "wlan0", setOf("10.0.0.5", "fe80::1")))
        assertTrue(changes.linkChanged(1, "wlan0", setOf("10.0.0.9", "fe80::1")))
        assertTrue(changes.linkChanged(1, "wlan1", setOf("10.0.0.9", "fe80::1")))
        assertFalse(changes.linkChanged(7, "tun0", setOf("100.64.0.3")))
    }
}
