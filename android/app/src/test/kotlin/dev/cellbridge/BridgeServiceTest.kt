package dev.cellbridge

import android.content.Context
import android.content.Intent
import android.app.Notification
import android.app.NotificationManager
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.Before
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class BridgeServiceTest {
    @Before fun launcherActivity() {
        val context = RuntimeEnvironment.getApplication()
        val launch = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER).setPackage(context.packageName)
        shadowOf(context.packageManager).addResolveInfoForIntent(launch,
            android.content.pm.ResolveInfo().apply {
                activityInfo = android.content.pm.ActivityInfo().apply {
                    packageName = context.packageName
                    name = "dev.cellbridge.cellbridge.MainActivity"
                }
            })
    }
    @Test fun location_setting_changes_refresh_the_enabled_bridge() {
        val service = Robolectric.buildService(BridgeService::class.java).create()
        var checks = 0
        val networks = object : BridgeNetworks {
            override fun start(changed: () -> Unit) {}
            override fun current(): NetworkSelection? = null
            override fun bindCellular(network: android.net.Network) = false
            override fun wifiSocket(network: android.net.Network) = -1
            override fun unbind() {}
            override fun stop() {}
            override fun cellularControl(network: android.net.Network) = ""
            override fun wifiWaitingReason(): String { checks++; return "Waiting for home Wi-Fi" }
        }
        val native = object : BridgeFacade {
            override fun start(configJson: String, fd: Int) { fail("Must not start") }
            override fun stop() {}
            override fun snapshotJson() = "{}"
        }
        val controller = BridgeController(networks, native) { it() }
        controller.start(emptyMap())
        BridgeService::class.java.getDeclaredField("controller").apply { isAccessible = true }.set(service.get(), controller)
        try {
            val worker = BridgeService::class.java.getDeclaredField("worker").apply { isAccessible = true }
                .get(service.get()) as android.os.Handler
            val tick = BridgeService::class.java.getDeclaredField("tick").apply { isAccessible = true }
                .get(service.get()) as Runnable
            worker.removeCallbacks(tick)
            checks = 0
            service.get().sendBroadcast(Intent(android.location.LocationManager.MODE_CHANGED_ACTION))
            shadowOf(android.os.Looper.getMainLooper()).idle()
            shadowOf(worker.looper).idle()
            assertTrue("Location setting change must reevaluate eligibility", checks > 0)
        } finally { controller.stop(); service.destroy() }
    }
    @Test fun publication_skips_unchanged_notifications_and_tiles_but_not_transitions() {
        val policy = BridgePublication()
        val waiting = JSONObject().put("state", "error").put("error", "Waiting for home Wi-Fi")
        assertTrue(policy.notificationChanged(waiting, 0))
        assertFalse(policy.notificationChanged(waiting, 1000))
        assertTrue(policy.tileChanged(waiting))
        assertFalse(policy.tileChanged(waiting))
        val connected = JSONObject().put("state", "connected").put("rxBytesPerSec", "125000")
        assertTrue(policy.notificationChanged(connected, 1100))
        assertTrue(policy.tileChanged(connected))
        connected.put("rxBytesPerSec", "250000")
        assertFalse(policy.notificationChanged(connected, 1200))
        assertFalse(policy.tileChanged(connected))
        assertTrue(policy.notificationChanged(connected, 2100))
        assertFalse(policy.notificationChanged(connected, 3100))
        assertTrue(policy.notificationChanged(waiting, 3200))
        assertTrue(policy.tileChanged(waiting))
        val missingPermission = JSONObject().put("state", "error").put("error", "Grant precise location")
        assertTrue(policy.notificationChanged(missingPermission, 3250))
    }

    @Test fun publishing_unchanged_waiting_reuses_notification_and_disconnection_releases_wake_lock() {
        val service = Robolectric.buildService(BridgeService::class.java).create()
        val instance = service.get()
        val launch = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER).setPackage(instance.packageName)
        shadowOf(instance.packageManager).addResolveInfoForIntent(launch,
            android.content.pm.ResolveInfo().apply {
                activityInfo = android.content.pm.ActivityInfo().apply {
                    packageName = instance.packageName
                    name = "dev.cellbridge.cellbridge.MainActivity"
                }
            })
        var json = """{"state":"connected","diagnostics":[]}"""
        val networks = object : BridgeNetworks {
            override fun start(changed: () -> Unit) {}
            override fun current() = NetworkSelection(
                org.robolectric.shadows.ShadowNetwork.newInstance(1),
                org.robolectric.shadows.ShadowNetwork.newInstance(2))
            override fun bindCellular(network: android.net.Network) = true
            override fun wifiSocket(network: android.net.Network) = 77
            override fun unbind() {}
            override fun stop() {}
            override fun cellularControl(network: android.net.Network) = ""
        }
        val native = object : BridgeFacade {
            override fun start(configJson: String, fd: Int) {}
            override fun stop() {}
            override fun snapshotJson() = json
        }
        val controller = BridgeController(networks, native) { it() }
        controller.start(emptyMap())
        BridgeService::class.java.getDeclaredField("controller").apply { isAccessible = true }.set(instance, controller)
        val publish = BridgeService::class.java.getDeclaredMethod("publish").apply { isAccessible = true }
        val wakeField = BridgeService::class.java.getDeclaredField("wakeLock").apply { isAccessible = true }
        try {
            publish.invoke(instance)
            val wake = wakeField.get(instance) as android.os.PowerManager.WakeLock
            assertTrue(wake.isHeld)
            json = """{"state":"error","error":"Waiting for home Wi-Fi","diagnostics":[]}"""
            publish.invoke(instance)
            assertFalse(wake.isHeld)
            val manager = instance.getSystemService(NotificationManager::class.java)
            val first = shadowOf(manager).allNotifications.single()
            publish.invoke(instance)
            assertSame(first, shadowOf(manager).allNotifications.single())
        } finally {
            controller.stop()
            service.destroy()
        }
    }
    @Test fun service_posts_foreground_notification_before_network_work() {
        val service = Robolectric.buildService(BridgeService::class.java).create()
        assertTrue(shadowOf(service.get()).isForegroundStopped.not())
        assertNotNull(shadowOf(service.get()).lastForegroundNotification)
        service.destroy()
    }

    @Test fun notification_title_is_the_status() {
        // Title carries the status; the old "CellBridge" title and the
        // content-text subtitle are gone.
        assertEquals("Connected: 0 Mb/s Down", notificationTitle("connected"))
        assertEquals("Connected: 0.1 Mb/s Down", notificationTitle("connected", "12500"))
        assertEquals("Connected: 40 Mb/s Down", notificationTitle("connected", "5000000"))
        assertEquals("Connected: 0.1 Mb/s Up", notificationTitle("connected", "0", "12500"))
        assertEquals("Connected: 10 Mb/s Down", notificationTitle("connected", "1250000", "12500"))
        assertEquals("Connected: 1 Mb/s Down", notificationTitle("connected", "125000", "125000"))
        assertEquals("Disconnected", notificationTitle("connecting"))
        assertEquals("Disconnected", notificationTitle("idle"))
        assertEquals("Disconnected", notificationTitle("error"))
    }

    @Test fun connected_notification_has_no_subtitle() {
        val connected = JSONObject().put("state", "connected")
            .put("rxBytesPerSec", "5000000").put("txBytesPerSec", "3750000")
        assertNull(notificationSubtitle(connected))
        for (state in listOf("connecting", "idle", "error")) {
            assertNull(notificationSubtitle(JSONObject().put("state", state)))
        }
        assertNull(notificationSubtitle(null))
        assertNull(notificationSubtitle(JSONObject().put("state", "connected")))
    }

    @Test fun format_mbps_uses_the_shared_rule() {
        assertEquals("40", formatMbps("5000000"))
        assertEquals("10", formatMbps("1250000"))
        assertEquals("3.4", formatMbps("425000"))
        assertEquals("0.4", formatMbps("50000"))
        assertEquals("0", formatMbps("0"))
        assertEquals("0", formatMbps("not-a-number"))
        assertEquals("0.2", formatMbps("18750"))
        assertEquals("1", formatMbps("118750"))
        assertEquals("10", formatMbps("1243750"))
        assertEquals("147573952589676", formatMbps("18446744073709551615"))
    }

    @Test fun failure_clears_the_previously_connected_notification_subtitle() {
        val service = Robolectric.buildService(BridgeService::class.java).create()
        try {
            val instance = service.get()
            val launch = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
                .setPackage(instance.packageName)
            shadowOf(instance.packageManager).addResolveInfoForIntent(launch,
                android.content.pm.ResolveInfo().apply {
                    activityInfo = android.content.pm.ActivityInfo().apply {
                        packageName = instance.packageName
                        name = "dev.cellbridge.cellbridge.MainActivity"
                    }
                })
            val manager = instance.getSystemService(NotificationManager::class.java)
            manager.notify(51820, Notification.Builder(instance, "cellbridge")
                .setContentTitle("Connected").setContentText("40-30").build())
            BridgeService::class.java.getDeclaredMethod("fail", String::class.java).apply {
                isAccessible = true
            }.invoke(instance, "Test failure")
            val notification = shadowOf(manager).allNotifications.single()
            assertEquals("Disconnected", notification.extras.getString(Notification.EXTRA_TITLE))
        assertEquals("Test failure", notification.extras.getString(Notification.EXTRA_TEXT))
        } finally {
            service.destroy()
        }
    }

    @Test fun boot_starts_native_service_only_when_configuration_exists() {
        val context = RuntimeEnvironment.getApplication()
        val store = object : ConfigStore {
            var saved: Map<String, Any?>? = null
            override fun read() = saved
            override fun write(value: Map<String, Any?>) { saved = value }
        }
        val receiver = BootReceiver { store }
        receiver.onReceive(context, Intent(Intent.ACTION_BOOT_COMPLETED))
        assertNull(shadowOf(context).nextStartedService)
        store.write(mapOf("privateKey" to "redacted"))
        receiver.onReceive(context, Intent(Intent.ACTION_BOOT_COMPLETED))
        assertEquals(BridgeService::class.java.name, shadowOf(context).nextStartedService.component!!.className)
    }

    @Test fun app_update_restarts_a_configured_bridge() {
        val context = RuntimeEnvironment.getApplication()
        val store = object : ConfigStore {
            var saved: Map<String, Any?>? = null
            override fun read() = saved
            override fun write(value: Map<String, Any?>) { saved = value }
        }
        val receiver = BootReceiver { store }
        receiver.onReceive(context, Intent(Intent.ACTION_MY_PACKAGE_REPLACED))
        assertNull(shadowOf(context).nextStartedService)
        store.write(mapOf("privateKey" to "redacted"))
        receiver.onReceive(context, Intent(Intent.ACTION_MY_PACKAGE_REPLACED))
        assertEquals(BridgeService::class.java.name, shadowOf(context).nextStartedService.component!!.className)
    }

    @Test fun unrelated_broadcasts_do_not_start_the_bridge() {
        val context = RuntimeEnvironment.getApplication()
        val store = object : ConfigStore {
            override fun read(): Map<String, Any?> = mapOf("privateKey" to "redacted")
            override fun write(value: Map<String, Any?>) {}
        }
        BootReceiver { store }.onReceive(context, Intent(Intent.ACTION_PACKAGE_REPLACED))
        assertNull(shadowOf(context).nextStartedService)
    }

    /** Robolectric does not resolve manifest receivers, so read the manifest's receiver entry. */
    @Test fun manifest_routes_boot_and_update_to_the_receiver() {
        val manifest = java.io.File("src/main/AndroidManifest.xml").readText()
        val receiver = Regex("""<receiver android:name="dev\.cellbridge\.BootReceiver".*?</receiver>""", RegexOption.DOT_MATCHES_ALL)
            .find(manifest)?.value ?: error("BootReceiver is not declared")
        for (action in listOf(Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED)) {
            assertTrue(action, receiver.contains("<action android:name=\"$action\"/>"))
        }
    }
}
