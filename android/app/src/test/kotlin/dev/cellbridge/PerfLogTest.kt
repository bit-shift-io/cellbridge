package dev.cellbridge

import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class PerfLogTest {
    private fun snapshot(state: String, retransmits: Int = 0) = JSONObject()
        .put("state", state)
        .put("perf", JSONObject().put("tcp_out_retransmits", retransmits))

    @Test fun logs_while_connected_at_most_once_per_interval() {
        val log = PerfLog(intervalMs = 10_000)
        assertEquals("{\"tcp_out_retransmits\":3}", log.due(snapshot("connected", 3), now = 0))
        assertNull(log.due(snapshot("connected", 4), now = 9_999))
        assertEquals("{\"tcp_out_retransmits\":5}", log.due(snapshot("connected", 5), now = 10_000))
    }

    @Test fun stays_quiet_when_not_connected_or_without_counters() {
        val log = PerfLog()
        assertNull(log.due(snapshot("connecting"), now = 0))
        assertNull(log.due(snapshot("error"), now = 0))
        assertNull(log.due(JSONObject().put("state", "connected"), now = 0))
        assertNotNull("the first connected snapshot still logs", log.due(snapshot("connected"), now = 0))
    }
}
