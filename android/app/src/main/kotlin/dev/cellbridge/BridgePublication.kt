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
