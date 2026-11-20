package dev.cellbridge

import android.Manifest
import android.location.LocationManager
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
class WifiAccessTest {
    @Test @Config(sdk = [24, 30])
    fun legacy_name_is_used_only_when_the_selected_network_has_the_connection_address() {
        val context = RuntimeEnvironment.getApplication()
        val cm = context.getSystemService(android.net.ConnectivityManager::class.java)
        val manager = context.getSystemService(android.net.wifi.WifiManager::class.java)
        val info = org.robolectric.shadows.ShadowWifiInfo.newInstance()
        shadowOf(info).setSSID("spud_5")
        shadowOf(info).setInetAddress(java.net.InetAddress.getByName("192.168.8.2"))
        shadowOf(manager).setConnectionInfo(info)
        val selected = org.robolectric.shadows.ShadowNetwork.newInstance(777)
        val access = WifiAccess(context)
        assertNull(access.ssid(selected, null))
        val link = android.net.LinkProperties().apply {
            addAddress(this, "192.168.8.2/24")
        }
        shadowOf(cm).setLinkProperties(selected, link)
        assertEquals("spud_5", access.ssid(selected, null))
        shadowOf(cm).setLinkProperties(selected, android.net.LinkProperties().apply {
            addAddress(this, "192.168.9.2/24")
        })
        assertNull(access.ssid(selected, null))
    }

    private fun addAddress(properties: android.net.LinkProperties, address: String) {
        val link = org.robolectric.util.ReflectionHelpers.callConstructor(
            android.net.LinkAddress::class.java,
            org.robolectric.util.ReflectionHelpers.ClassParameter.from(java.net.InetAddress::class.java,
                java.net.InetAddress.getByName(address.substringBefore('/'))),
            org.robolectric.util.ReflectionHelpers.ClassParameter.from(Int::class.javaPrimitiveType, 24))
        org.robolectric.util.ReflectionHelpers.callInstanceMethod<Boolean>(
            properties, "addLinkAddress",
            org.robolectric.util.ReflectionHelpers.ClassParameter.from(android.net.LinkAddress::class.java, link))
    }
    @Test @Config(sdk = [31, 35])
    fun unknown_secondary_wifi_never_inherits_primary_legacy_name() {
        val context = RuntimeEnvironment.getApplication()
        val manager = context.getSystemService(android.net.wifi.WifiManager::class.java)
        val primary = org.robolectric.shadows.ShadowWifiInfo.newInstance()
        shadowOf(primary).setSSID("spud_5")
        shadowOf(manager).setConnectionInfo(primary)
        val selected = org.robolectric.shadows.ShadowNetwork.newInstance(777)
        val access = WifiAccess(context)
        assertNull(access.ssid(selected, "<unknown ssid>"))
        assertNull(access.ssid(selected, null))
        assertEquals("public", access.ssid(selected, "\"public\""))
        assertEquals("spud_5", access.ssid(selected, "\"spud_5\""))
    }
    @Test @Config(sdk = [24, 30, 31, 35])
    fun precise_permission_and_location_are_required_and_changes_are_observed() {
        val context = RuntimeEnvironment.getApplication()
        val access = WifiAccess(context)
        shadowOf(context).denyPermissions(Manifest.permission.ACCESS_FINE_LOCATION)
        assertTrue(access.permissionStatus().contains("precise location"))
        shadowOf(context).grantPermissions(Manifest.permission.ACCESS_COARSE_LOCATION)
        assertTrue(access.permissionStatus().contains("precise location"))
        shadowOf(context).grantPermissions(Manifest.permission.ACCESS_FINE_LOCATION)
        if (android.os.Build.VERSION.SDK_INT >= 29) {
            assertTrue(access.permissionStatus().contains("Allow all the time"))
            shadowOf(context).grantPermissions(Manifest.permission.ACCESS_BACKGROUND_LOCATION)
        }
        val location = context.getSystemService(LocationManager::class.java)
        shadowOf(location).setLocationEnabled(false)
        assertTrue(access.permissionStatus().contains("Location"))
        shadowOf(location).setLocationEnabled(true)
        assertEquals("ready", access.permissionStatus())
        assertNull(access.waitingReason("\"SPUD_5\"", "spud*"))
        assertTrue(access.waitingReason("public", "spud*")!!.contains("home Wi-Fi"))
        assertTrue(access.waitingReason("<unknown ssid>", "*")!!.contains("unavailable"))
        assertNotNull(access.waitingReason("spud_5", ""))
        shadowOf(context).denyPermissions(Manifest.permission.ACCESS_FINE_LOCATION)
        assertNotEquals("ready", access.permissionStatus())
        assertNotNull(access.waitingReason("spud_5", "spud*"))
    }
}
