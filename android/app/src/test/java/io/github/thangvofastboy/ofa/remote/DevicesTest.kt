package io.github.thangvofastboy.ofa.remote

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DevicesTest {
    @Test
    fun buildsAndValidatesDeviceArgs() {
        assertEquals(listOf("host", "select", "ssh-box"), hostSelectArgs(" ssh-box "))
        assertNull(hostSelectArgs("  "))
        assertNull(hostSelectArgs("box\n"))

        assertEquals(listOf("ports", "forward", "3000"), portForwardArgs(3000))
        assertEquals(listOf("ports", "unforward", "3000"), portUnforwardArgs(3000))
        assertEquals(listOf("ports", "open", "8080"), portOpenArgs(8080))
        assertNull(portForwardArgs(0))
        assertNull(portForwardArgs(70000))

        assertEquals(listOf("processes", "--pane", "w_1:p1"), processesListArgs("w_1:p1"))
        assertNull(processesListArgs(""))
        assertEquals(listOf("processes", "kill", "42", "--pane", "w_1:p1"), processKillArgs("w_1:p1", 42))
        assertNull(processKillArgs("w_1:p1", 0))
        assertNull(processKillArgs("w_1\np1", 42))

        assertEquals(listOf("teleport", "--to", "mini"), teleportArgs("mini"))
        assertEquals(listOf("teleport", "--to", "mini", "feat/x"), teleportArgs("mini", "feat/x"))
        assertNull(teleportArgs(""))
        assertNull(teleportArgs("mini", "bad\nwt"))
    }

    @Test
    fun parsesHostsPortsSystemAndProcessesJson() {
        val hosts = parseHosts(
            JSONArray(
                """[{"id":"local","label":"This PC","status":"connected","selected":true},
                    {"id":"box","label":"Box","status":"idle","selected":false}]""",
            ),
        )
        assertEquals(2, hosts.size)
        assertTrue(hosts[0].selected)
        assertEquals("Box", hosts[1].label)

        val ports = parsePorts(
            JSONObject(
                """{"host":"box","workspace":"w_1",
                    "listening":[{"port":3000,"bind":"127.0.0.1:3000","process":"node","local_url":null}],
                    "forwards":[{"host":"box","port":3000,"state":"listening","local_url":"http://127.0.0.1:3000","reason":null}]}""",
            ),
        )
        assertEquals(1, ports.listening.size)
        assertEquals("node", ports.listening[0].process)
        assertNull(ports.listening[0].localUrl)
        assertEquals("listening", ports.forwards[0].state)

        val sys = parseSystem(
            JSONObject(
                """{"load":{"host":"box","cpu_percent":12.5,"memory_used":1024,"memory_total":4096,"cores":8,"load":[0.5,0.4,0.3]}}""",
            ),
        )
        assertEquals("box", sys.host)
        assertEquals(12.5, sys.cpuPercent!!, 0.01)
        assertEquals(listOf(0.5, 0.4, 0.3), sys.load)

        val procs = parseProcesses(
            JSONObject(
                """{"pane":"w_1:p1","hidden":1,"cpu":3.0,"memory":2048,
                    "processes":[
                        {"pid":10,"parent":1,"depth":0,"name":"zsh","command":"zsh","cpu":0.0,"memory":1024,"foreground":false},
                        {"pid":42,"parent":10,"depth":1,"name":"cargo","command":"cargo test","cpu":3.0,"memory":1024,"foreground":true}
                    ]}""",
            ),
        )
        assertEquals("w_1:p1", procs.pane)
        assertEquals(2, procs.processes.size)
        assertTrue(procs.processes[1].foreground)
        assertEquals(42, procs.processes[1].pid)
    }
}
