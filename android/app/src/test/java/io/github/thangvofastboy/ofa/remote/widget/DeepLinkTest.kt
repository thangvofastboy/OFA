package io.github.thangvofastboy.ofa.remote.widget

import io.github.thangvofastboy.ofa.remote.AGENTS_TAB
import io.github.thangvofastboy.ofa.remote.Server
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class DeepLinkTest {
    private val office = Server("office", "http://10.0.0.1:8787", "token-office")
    private val home = Server("home", "http://10.0.0.2:8787", "token-home")
    private val paired = listOf(office, home)

    @Test
    fun pairedOriginOpensThatComputersAgentsTab() {
        assertEquals(DeepLink(home, AGENTS_TAB), deepLink(paired, home.origin, TAB_AGENTS))
        assertEquals(DeepLink(office, AGENTS_TAB), deepLink(paired, office.origin, TAB_AGENTS))
    }

    @Test
    fun unpairedOriginIsIgnored() {
        assertNull(deepLink(paired, "http://10.0.0.9:8787", TAB_AGENTS))
        assertNull(deepLink(emptyList(), office.origin, TAB_AGENTS))
    }

    @Test
    fun originMustMatchExactly() {
        assertNull(deepLink(paired, office.origin + "/", TAB_AGENTS))
        assertNull(deepLink(paired, office.origin.uppercase(), TAB_AGENTS))
        assertNull(deepLink(paired, " " + office.origin, TAB_AGENTS))
        assertNull(deepLink(paired, "", TAB_AGENTS))
    }

    @Test
    fun missingOrOtherTabIsIgnored() {
        assertNull(deepLink(paired, office.origin, null))
        assertNull(deepLink(paired, office.origin, "terminal"))
        assertNull(deepLink(paired, office.origin, "3"))
        assertNull(deepLink(paired, null, TAB_AGENTS))
    }
}
