package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CrossHostTest {
    @Test
    fun toAgentsKeepsIdenticalIdsAcrossDifferentHostsAndParsesHostList() {
        val raw = JSONObject(
            """
            {
              "selected_host_id": "ssh:work",
              "hosts": [
                {"id": "local", "label": "Laptop", "remote": false, "selected": false},
                {"id": "ssh:work", "label": "Workstation", "remote": true, "selected": true}
              ],
              "workspaces": [
                {"id": "w_1", "host_id": "local", "host_label": "Laptop", "label": "ofa", "status": "idle", "focused": false},
                {"id": "w_1", "host_id": "ssh:work", "host_label": "Workstation", "label": "backend", "status": "working", "focused": true}
              ],
              "tabs": [
                {"id": "t_1", "workspace_id": "w_1", "host_id": "local", "host_label": "Laptop", "number": 1, "label": "LocalTab", "status": "idle", "focused": false},
                {"id": "t_1", "workspace_id": "w_1", "host_id": "ssh:work", "host_label": "Workstation", "number": 1, "label": "RemoteTab", "status": "working", "focused": true}
              ],
              "agents": [
                {"pane_id": "p_1", "workspace_id": "w_1", "tab_id": "t_1", "host_id": "local", "host_label": "Laptop", "label": "claude", "status": "idle", "focused": false},
                {"pane_id": "p_1", "workspace_id": "w_1", "tab_id": "t_1", "host_id": "ssh:work", "host_label": "Workstation", "label": "claude", "status": "working", "focused": true}
              ]
            }
            """.trimIndent(),
        )
        val parsed = raw.toAgents()
        assertEquals("ssh:work", parsed.selectedHostId)
        assertEquals(2, parsed.hosts.size)
        assertTrue(parsed.hosts[1].remote)
        assertTrue(parsed.hosts[1].selected)
        assertEquals(2, parsed.workspaces.size)
        assertEquals("Laptop", parsed.workspaces[0].hostLabel)
        assertEquals("Workstation", parsed.workspaces[1].hostLabel)
        assertEquals(2, parsed.agents.size)
        assertFalse(parsed.agents[0].focused)
        assertTrue(parsed.agents[1].focused)

        val localTab = tabOf(parsed.agents[0], parsed.tabs)
        val remoteTab = tabOf(parsed.agents[1], parsed.tabs)
        assertEquals("LocalTab", localTab?.label)
        assertEquals("RemoteTab", remoteTab?.label)
        assertEquals("RemoteTab · claude", chipLabel(parsed.agents[1], parsed.tabs))
        assertNull(tabOf(parsed.agents[0].copy(hostId = "other"), parsed.tabs))
    }
}
