package dev.cellbridge

import android.Manifest
import android.app.Activity
import android.app.AlertDialog
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.location.LocationManager
import android.net.Uri
import android.net.Network
import android.net.ConnectivityManager
import android.net.wifi.WifiManager
import android.os.Build
import android.provider.Settings

/** Reads connection names only; never requests a location fix or Wi-Fi scan. */
class WifiAccess(private val context: Context) {
    fun waitingReason(ssid: String?, patterns: String): String? {
        val permission = permissionStatus()
        return when {
            permission != "ready" -> permission
            HomeWifiPolicy.normalizeSsid(ssid) == null -> "Wi-Fi name unavailable; allow home Wi-Fi detection"
            !HomeWifiPolicy.matches(patterns, ssid) -> "Waiting for home Wi-Fi"
            else -> null
        }
    }

    fun permissionStatus(): String {
        if (context.checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) != PackageManager.PERMISSION_GRANTED)
            return "Grant precise location permission to read home Wi-Fi names"
        if (Build.VERSION.SDK_INT >= 29 &&
            context.checkSelfPermission(Manifest.permission.ACCESS_BACKGROUND_LOCATION) != PackageManager.PERMISSION_GRANTED)
            return "Choose Location → Allow all the time in app settings for automatic home reconnection"
        val location = context.getSystemService(LocationManager::class.java)
        val enabled = if (Build.VERSION.SDK_INT >= 28) location.isLocationEnabled else
            location.isProviderEnabled(LocationManager.GPS_PROVIDER) || location.isProviderEnabled(LocationManager.NETWORK_PROVIDER)
        if (!enabled) return "Enable Android Location to read home Wi-Fi names"
        return "ready"
    }

    @Suppress("DEPRECATION")
    fun ssid(network: Network, callbackSsid: String?): String? {
        HomeWifiPolicy.normalizeSsid(callbackSsid)?.let { return it }
        // Multi-STA exists on Android 12+: global connectionInfo identifies the
        // primary Wi-Fi, not necessarily this network. Never substitute it.
        if (Build.VERSION.SDK_INT >= 31) return null
        return try {
            val info = context.applicationContext.getSystemService(WifiManager::class.java)?.connectionInfo ?: return null
            if (info.ipAddress == 0) return null
            val addresses = context.getSystemService(ConnectivityManager::class.java)
                .getLinkProperties(network)?.linkAddresses ?: return null
            val expected = ByteArray(4) { (info.ipAddress ushr (it * 8)).toByte() }
            if (addresses.none { it.address.address.contentEquals(expected) }) return null
            HomeWifiPolicy.normalizeSsid(info.ssid)
        } catch (_: SecurityException) { null }
    }

    companion object {
        fun request(activity: Activity) {
            val status = WifiAccess(activity).permissionStatus()
            if (status == "ready") return
            AlertDialog.Builder(activity)
                .setTitle("Allow home Wi-Fi detection")
                .setMessage("$status.\n\nAndroid treats Wi-Fi names as location information. CellBridge reads only the connected Wi-Fi name, not your GPS position. Background access lets it reconnect while the screen is off.")
                .setNegativeButton("Not now", null)
                .setPositiveButton("Continue") { _, _ ->
                    if (activity.checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) != PackageManager.PERMISSION_GRANTED &&
                        !activity.getPreferences(Context.MODE_PRIVATE).getBoolean("wifiPermissionRequested", false)) {
                        activity.getPreferences(Context.MODE_PRIVATE).edit().putBoolean("wifiPermissionRequested", true).apply()
                        activity.requestPermissions(arrayOf(Manifest.permission.ACCESS_COARSE_LOCATION, Manifest.permission.ACCESS_FINE_LOCATION), 51821)
                    } else if (status.startsWith("Enable Android Location")) {
                        activity.startActivity(Intent(Settings.ACTION_LOCATION_SOURCE_SETTINGS))
                    } else {
                        activity.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${activity.packageName}")))
                    }
                }.show()
        }
    }
}
