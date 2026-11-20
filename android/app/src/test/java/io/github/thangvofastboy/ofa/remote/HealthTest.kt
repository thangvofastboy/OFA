package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Test

class HealthTest {
    private val gib = 1024L * 1024 * 1024

    private fun health(
        cpu: Double? = 34.2,
        used: Long? = 12 * gib,
        total: Long? = 32 * gib,
        disk: Double? = 81.0,
    ) = Health(cpu, used, total, disk)

    @Test
    fun theLineReadsCpuRamAndDisk() {
        val line = parts(health()).joinToString(" · ") { "${it.gauge} ${it.value}" }
        assertEquals("Cpu 34% · Ram 12/32 GB · Disk 81%", line)
    }

    @Test
    fun aReadingTheComputerCouldNotGiveIsLeftOut() {
        assertEquals(listOf(Gauge.Ram, Gauge.Disk), parts(health(cpu = null)).map { it.gauge })
        assertEquals(listOf(Gauge.Cpu, Gauge.Disk), parts(health(used = null)).map { it.gauge })
        assertEquals(listOf(Gauge.Cpu, Gauge.Disk), parts(health(total = 0)).map { it.gauge })
        assertEquals(emptyList<Part>(), parts(health(null, null, null, null)))
    }

    @Test
    fun smallMemoryKeepsATenthAndBigMemoryIsWhole() {
        assertEquals("3.5", gigabytes(3 * gib + gib / 2))
        assertEquals("8", gigabytes(8 * gib))
        assertEquals("16", gigabytes(16 * gib - gib / 4))
        assertEquals("0", gigabytes(0))
    }

    @Test
    fun readingsTurnWarningAtTheComputersThresholdAndCriticalFromNinety() {
        assertEquals(Level.Ok, level(74.9, 75.0))
        assertEquals(Level.Warn, level(75.0, 75.0))
        assertEquals(Level.Warn, level(89.9, 75.0))
        assertEquals(Level.Bad, level(90.0, 75.0))
        assertEquals(Level.Ok, level(null, 75.0))
    }

    @Test
    fun eachReadingUsesItsOwnThreshold() {
        // 70 % is under the CPU's 75, 26/32 GB is over memory's 80, 79 % is under the disk's 80.
        val shown = parts(health(cpu = 70.0, used = 26 * gib, total = 32 * gib, disk = 79.0))
        assertEquals(listOf(Level.Ok, Level.Warn, Level.Ok), shown.map { it.level })
        // The computer's own thresholds win over the defaults.
        val custom = Health(70.0, 10 * gib, 32 * gib, 50.0, Warn(cpu = 60.0, memory = 30.0, disk = 90.0))
        assertEquals(listOf(Level.Warn, Level.Warn, Level.Ok), parts(custom).map { it.level })
    }

    @Test
    fun memoryPercentComesFromUsedOverTotal() {
        assertEquals(37.5, health().memoryPercent!!, 0.001)
        assertEquals(null, health(total = 0).memoryPercent)
        assertEquals(null, health(used = null).memoryPercent)
    }
}
