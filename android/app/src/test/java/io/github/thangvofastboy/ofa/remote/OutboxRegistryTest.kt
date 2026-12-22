package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

class OutboxRegistryTest {
    private val disk = HashMap<String, List<Queued>>()
    private var opened = 0
    private val registry = OutboxRegistry { origin ->
        opened++
        val load: () -> List<Queued> = { disk[origin].orEmpty() }
        val save: (List<Queued>) -> Unit = { disk[origin] = it }
        load to save
    }

    private fun queued(text: String) = Queued(text, "p1", "w1", "claude", 0)

    @Test
    fun everyScreenOfAComputerGetsTheSameQueue() {
        val app = registry.of("http://pc")
        val bubble = registry.of("http://pc")
        assertSame(app, bubble)
        assertNotSame(app, registry.of("http://other"))
        assertEquals(2, opened)
    }

    @Test
    fun aPromptQueuedOnOneScreenIsSeenOnTheOtherAndOnDisk() {
        val a = queued("a")
        registry.of("http://pc").keep(listOf(a))
        assertEquals(listOf(a), registry.of("http://pc").items)
        assertEquals(listOf(a), disk["http://pc"])
    }

    @Test
    fun aPromptSentFromOneScreenIsNotSentAgainFromTheOther() = runBlocking {
        val a = queued("a")
        val app = registry.of("http://pc")
        app.keep(listOf(a))
        val agents = { listOf(Agent("p1", "w1", "claude", null, "idle", false)) }
        val typed = mutableListOf<Input>()
        val bubble = registry.of("http://pc")
        flushQueue({ bubble.items }, 0, agents, { _, inputs -> typed += inputs }, bubble::keep)
        val sentOnce = typed.size
        assertTrue(sentOnce > 0)
        flushQueue({ app.items }, 0, agents, { _, inputs -> typed += inputs }, app::keep)
        assertEquals(sentOnce, typed.size)
        assertTrue(app.items.isEmpty())
    }

    @Test
    fun forgettingClearsTheLiveQueueAndKeepsOneInstance() {
        val live = registry.of("http://pc")
        live.keep(listOf(queued("a")))
        registry.forget("http://pc")
        assertTrue(live.items.isEmpty())
        assertEquals(emptyList<Queued>(), disk["http://pc"])
        assertSame(live, registry.of("http://pc"))
    }

    @Test
    fun theQueueStartsFromWhatIsOnDisk() {
        val a = queued("a")
        disk["http://pc"] = listOf(a)
        assertEquals(listOf(a), registry.of("http://pc").items)
    }
}
