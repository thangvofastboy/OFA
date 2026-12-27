package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A scan the computer ran on an SSH device: the phone names it, only reads it, and never offers removal there. */
class CleanupDeviceTest {
    private fun view(extra: String) = JSONObject(
        """
        {
          "setting": "confirm_on_phone",
          "state": {"state": "report", "last_removal": null, "report": {}},
          "scan": {"id": 42, "window": "w-abc"},
          "lines": [
            {"id": 7, "group": "dev_caches", "kind": "dev_cache", "name": "yarn", "size": {"bytes": 2048, "exact": false}, "ticked": true, "phone": false}
          ],
          "more": {}
          $extra
        }
        """.trimIndent(),
    ).toCleanupView()

    @Test
    fun aDevicesScanIsNamedAndOnlyRead() {
        val device = view(""", "host": "user@b"""")
        assertEquals("user@b", device.host)
        assertFalse(cleanupMayRemove(device))
        // Even a line marked for the phone is not offered on a device.
        val marked = device.copy(lines = device.lines.map { it.copy(phone = true) })
        assertFalse(cleanupMayRemove(marked))
    }

    @Test
    fun thisComputersScanNamesNoDeviceAndMayRemove() {
        val local = view("")
        assertNull(local.host)
        assertTrue(cleanupMayRemove(local))
        assertFalse(cleanupMayRemove(null))
        // An empty host is no device name: read as this computer's.
        assertNull(view(""", "host": "" """).host)
    }

    @Test
    fun theComputersSshDeviceRefusalHasItsOwnCase() {
        assertEquals(CleanupRefusal.SshDevice, cleanupRefusal(ApiError(403, "ssh_device", "Confirm a clean up on an SSH device at the computer")))
    }

    @Test
    fun itemsTheDeviceMayAlreadyHaveRemovedAreReadApart() {
        val report = JSONObject(
            """
            {
              "freed": [], "skipped": [{"name": "old", "reason": "changed"}], "more_skipped": 0, "space": [],
              "unconfirmed": [{"name": "yarn", "reason": "the device did not answer"}], "more_unconfirmed": 2
            }
            """.trimIndent(),
        ).toCleanupReport()
        assertEquals(listOf(CleanupSkipped("yarn", "the device did not answer")), report.unconfirmed)
        assertEquals(2, report.moreUnconfirmed)
        assertEquals(listOf(CleanupSkipped("old", "changed")), report.skipped)
        // An older computer sends neither.
        val old = JSONObject("""{"freed": [], "skipped": [], "more_skipped": 0, "space": []}""").toCleanupReport()
        assertTrue(old.unconfirmed.isEmpty())
        assertEquals(0, old.moreUnconfirmed)
    }
}
