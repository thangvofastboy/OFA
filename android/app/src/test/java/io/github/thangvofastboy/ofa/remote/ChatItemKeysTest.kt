package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Test

class ChatItemKeysTest {
    @Test
    fun keysSurviveTheWindowSliding() {
        val window = (1..60).map { ChatItem.User("message $it") }
        val slid = window.drop(1) + ChatItem.User("message 61")
        val before = chatItemKeys(window)
        val after = chatItemKeys(slid)
        assertEquals(before.drop(1), after.dropLast(1))
    }

    @Test
    fun repeatsGetDistinctKeys() {
        val items = listOf(
            ChatItem.Tool("Bash", "cargo test", "done"),
            ChatItem.Tool("Bash", "cargo test", "done"),
            ChatItem.User("ok"),
            ChatItem.Assistant("ok"),
        )
        val keys = chatItemKeys(items)
        assertEquals(keys.size, keys.toSet().size)
    }

    @Test
    fun liveMessageKeepsItsKeyWhileItGrowsOrFinishes() {
        val reply = "a".repeat(100)
        val running = chatItemKeys(listOf(ChatItem.Assistant(reply), ChatItem.Tool("Read", "x", "running")))
        val done = chatItemKeys(listOf(ChatItem.Assistant(reply + " more"), ChatItem.Tool("Read", "x", "done")))
        assertEquals(running, done)
    }
}
