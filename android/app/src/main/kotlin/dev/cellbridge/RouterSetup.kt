package dev.cellbridge

import android.content.SharedPreferences
import android.util.Base64
import org.json.JSONObject
import java.net.Inet4Address
import java.net.InetAddress

/** Only phone identity and host pins may be persisted, never SSH credentials. */
class RouterSetupStore(private val prefs: SharedPreferences) {
    fun identity(): String? = prefs.getString("setup.phonePrivateKey", null)
    fun saveIdentity(key: String) {
        require(key.length == 44 && Base64.decode(key, Base64.NO_WRAP).size == 32) { "Invalid phone identity" }
        check(prefs.edit().putString("setup.phonePrivateKey", key).commit()) { "Could not save phone identity" }
    }
    fun pin(endpoint: String): String? = prefs.getString("setup.host.$endpoint", null)
    fun savePin(endpoint: String, fingerprint: String) {
        require(endpoint.isNotBlank() && endpoint.length <= 256)
        require(fingerprint.startsWith("SHA256:") && fingerprint.length <= 128)
        check(prefs.edit().putString("setup.host.$endpoint", fingerprint).commit()) { "Could not save router identity" }
    }
}

/** Excludes bridge startup/test operations without changing process binding. */
class RouterSetupLease : AutoCloseable {
    private var held = false
    @Synchronized fun acquire(): Boolean {
        if (held) return true
        held = BridgeController.tryBeginConnectionTest()
        return held
    }
    @Synchronized override fun close() {
        if (held) { held = false; BridgeController.endConnectionTest() }
    }
}

/** Whether a router setup snapshot is in a state where the job is still working. */
internal fun isRunning(snapshot: String): Boolean = try {
    JSONObject(snapshot).optString("state") in setOf("connecting", "uploading", "checkingInternet", "listingPhones", "registering")
} catch (_: Exception) { false }

/**
 * The Wi-Fi link's IPv4 next-hop: the first route with a real IPv4 gateway.
 * Connected routes report no gateway as null or the unspecified address
 * 0.0.0.0, and both are skipped, so this yields the default gateway rather than
 * the on-link network.
 */
internal fun firstIpv4Gateway(gateways: List<InetAddress?>): String? =
    gateways.firstOrNull { it is Inet4Address && !it.isAnyLocalAddress }?.hostAddress

/** What router setup needs from its caller, checked before any network is touched. */
internal class SetupInput(val host: String, val port: Int, val request: JSONObject) {
    companion object {
        /** @throws IllegalArgumentException when anything is out of range. */
        fun parse(host: String, port: Int, requestJson: String): SetupInput {
            val request = JSONObject(requestJson)
            val trimmed = host.trim()
            require(trimmed.isNotEmpty() && trimmed.length <= 253 && !trimmed.any { it.isWhitespace() } && port in 1..65535)
            val username = request.optString("username")
            val password = request.optString("password")
            require(username.isNotBlank() && username.length <= 128 && password.length <= 4096)
            // The Phones screen only lists and edits phones: no key or priority is sent.
            if (request.optString("mode", "register") != "phones") {
                val priority = request.optInt("priority", 0)
                require(priority in 1..10)
                require(request.optString("phonePublicKey").length == 44)
                val choice = if (request.isNull("phoneChoice")) null else request.optString("phoneChoice")
                require(choice == null || choice == "new" || Regex("(repair-)?wg[0-7]").matches(choice))
            }
            if (!request.isNull("phoneName") && request.has("phoneName")) {
                require(Regex("[A-Za-z0-9_.-]{1,64}").matches(request.optString("phoneName")))
            }
            return SetupInput(trimmed, port, request)
        }
    }
}

