package dev.cellbridge

import android.content.Context
import android.content.SharedPreferences

object HomeWifiPolicy {
    fun normalizeSsid(ssid: String?): String? =
        ssid?.removeSurrounding("\"")?.takeUnless { it.isEmpty() || it.equals("<unknown ssid>", true) }

    fun matches(patterns: String, ssid: String?): Boolean {
        val name = normalizeSsid(ssid) ?: return false
        return patterns.split(',').map { it.trim() }.filter { it.isNotEmpty() }.any { pattern ->
            val regex = pattern.split('*').joinToString(".*") { Regex.escape(it) }
            Regex(regex, setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL)).matches(name)
        }
    }
}

/** Android-only policy, deliberately separate from encrypted WireGuard config. */
class HomeWifiStore(private val prefs: SharedPreferences) {
    constructor(context: Context) : this(context.getSharedPreferences("cellbridge.home-wifi", Context.MODE_PRIVATE))

    var patterns: String
        get() = prefs.getString("patterns", "spud*") ?: "spud*"
        set(value) { check(prefs.edit().putString("patterns", value).commit()) }
}
