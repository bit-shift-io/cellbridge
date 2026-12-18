package dev.cellbridge

import org.json.JSONObject

/** Visible state only: counters/diagnostic timestamps must not churn System UI. */
internal class BridgePublication {
    private var notification: Pair<String, String?>? = null
    private var state: String? = null
    private var lastPost = 0L
    private var tile: TileStatus? = null

    fun notificationChanged(snapshot: JSONObject, now: Long): Boolean {
        val next = notificationTitle(
            snapshot.optString("state"),
            snapshot.optString("rxBytesPerSec", "0"),
            snapshot.optString("txBytesPerSec", "0"),
        ) to notificationSubtitle(snapshot)
        val nextState = snapshot.optString("state")
        if (next == notification) return false
        if (nextState == "connected" && state == "connected" && now - lastPost < 1000) return false
        notification = next
        state = nextState
        lastPost = now
        return true
    }

    fun tileChanged(snapshot: JSONObject): Boolean {
        val next = tileStatus(snapshot.toString())
        if (next == tile) return false
        tile = next
        return true
    }
}

/**
 * Decides when the native `perf` counters go to logcat.
 *
 * While connected, one line every [intervalMs] under the `CellBridgePerf` tag,
 * read with `adb logcat -s CellBridgePerf`. The counters are cumulative since
 * the bridge started, so a reader diffs consecutive lines for rates. Idle or
 * failed bridges log nothing, keeping the log quiet when there is no traffic.
 */
internal class PerfLog(private val intervalMs: Long = 10_000) {
    private var last: Long? = null

    /** The line to log now, or `null` if none is due. */
    fun due(snapshot: JSONObject, now: Long): String? {
        if (snapshot.optString("state") != "connected") return null
        val perf = snapshot.optJSONObject("perf") ?: return null
        val previous = last
        if (previous != null && now - previous < intervalMs) return null
        last = now
        return perf.toString()
    }

    companion object {
        const val TAG = "CellBridgePerf"
    }
}
