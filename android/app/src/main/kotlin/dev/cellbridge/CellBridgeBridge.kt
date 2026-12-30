package dev.cellbridge

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.os.ResultReceiver
import android.provider.Settings
import org.json.JSONObject
import java.lang.ref.WeakReference
import java.net.Inet4Address
import java.net.InetSocketAddress
import java.net.Socket
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * Everything the Rust app asks the OS for. Rust owns the screens and the
 * decisions; this object only answers questions and performs OS actions.
 * Methods are `@JvmStatic` so Rust finds them on `dev/cellbridge/CellBridgeBridge`.
 *
 * Any method may be called from a worker thread, never the main thread, and
 * throws on failure (the Rust side turns that into an error message).
 */
object CellBridgeBridge {
    @Volatile private var activity: WeakReference<Activity>? = null
    @Volatile private var appContext: Context? = null

    private val store by lazy { EncryptedConfigStore(context()) }
    private val setupStore by lazy { RouterSetupStore(openEncryptedPreferences(context())) }
    private val lease = RouterSetupLease()
    private val setupLock = Any()
    @Volatile private var native: NativeBridge? = null
    @Volatile private var socket: Socket? = null
    private var generation = 0
    private var cellularBound = false
    // Pre-API-29 ParcelFileDescriptor.fromSocket shares the socket's fd, so the
    // socket must outlive the handover or its finalizer closes Rust's fd.
    private val retained = java.util.concurrent.ConcurrentHashMap<Int, Socket>()

    @JvmStatic fun attach(host: Activity) {
        activity = WeakReference(host)
        appContext = host.applicationContext
    }

    private fun context(): Context = appContext ?: error("CellBridgeBridge.attach was not called")
    private fun onMain(block: (Activity) -> Unit) {
        val host = activity?.get() ?: error("no activity")
        host.runOnUiThread { block(host) }
    }

    // ---- saved settings -------------------------------------------------

    @JvmStatic fun loadConfigJson(): String? = store.read()?.let { JSONObject(it).toString() }

    @JvmStatic fun saveConfigJson(json: String) {
        val record = JSONObject(json)
        val map = mutableMapOf<String, Any?>()
        for (key in record.keys()) map[key] = record.get(key)
        store.write(map)
    }

    @JvmStatic fun homeWifi(): String = HomeWifiStore(context()).patterns
    @JvmStatic fun saveHomeWifi(patterns: String) { HomeWifiStore(context()).patterns = patterns }

    // ---- permissions and system screens ---------------------------------

    @JvmStatic fun wifiPermissionStatus(): String = WifiAccess(context()).permissionStatus()
    @JvmStatic fun requestWifiPermission() = onMain { WifiAccess.request(it) }
    @JvmStatic fun openWifiSettings() = onMain { it.startActivity(Intent(Settings.ACTION_WIFI_SETTINGS)) }
    @JvmStatic fun openAppSettings() = onMain {
        it.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", it.packageName, null)))
    }
    @JvmStatic fun batterySettings() = onMain { it.startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)) }

    // ---- the bridge service ---------------------------------------------

    @JvmStatic fun snapshotJson(): String = BridgeService.lastSnapshot

    @JvmStatic fun startBridge() {
        val host = activity?.get()
        if (host != null && Build.VERSION.SDK_INT >= 33 &&
            host.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            host.runOnUiThread { host.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 51820) }
        }
        command(BridgeService.START)
    }

    @JvmStatic fun stopBridge() { command(BridgeService.STOP) }

    /** The cellular public IPv4 as the service sees it, for Diagnostics. */
    @JvmStatic fun cellularControl(): String = command(BridgeService.CONTROL, "address") ?: "No response"

    /** Sends a command to the service and waits for its answer; throws if it fails or never answers. */
    private fun command(action: String, key: String = "snapshot"): String? {
        val done = CountDownLatch(1)
        var failed = false
        var answer: String? = null
        val receiver = object : ResultReceiver(Handler(Looper.getMainLooper())) {
            override fun onReceiveResult(code: Int, data: Bundle?) {
                failed = code != 0
                answer = data?.getString(key)
                done.countDown()
            }
        }
        BridgeService.command(context(), action, receiver)
        check(done.await(20, TimeUnit.SECONDS)) { "Android did not answer in time" }
        check(!failed) { "Native service operation failed; check diagnostics" }
        return answer
    }

    @JvmStatic fun diagnosticsJson(): String = BridgeService.lastSnapshot
    /** The name the person gave this device in system settings, else its model. */
    @JvmStatic fun deviceName(): String =
        runCatching { android.provider.Settings.Global.getString(context().contentResolver, "device_name") }.getOrNull()
            ?.takeIf { it.isNotBlank() } ?: android.os.Build.MODEL

    // ---- router setup ----------------------------------------------------

    @JvmStatic fun wifiGateway(): String? {
        val cm = context().getSystemService(ConnectivityManager::class.java)
        val wifi = NetworkBinder(cm).wifiNetwork() ?: return null
        // Default routes first, so a more specific static route's hop never wins.
        val gateways = cm.getLinkProperties(wifi)?.routes?.sortedByDescending { it.isDefaultRoute }?.map { it.gateway }
        return firstIpv4Gateway(gateways ?: emptyList())
    }

    @JvmStatic fun identity(): String? = setupStore.identity()
    @JvmStatic fun saveIdentity(key: String) = setupStore.saveIdentity(key)
    @JvmStatic fun hostPin(endpoint: String): String? = setupStore.pin(endpoint)
    @JvmStatic fun saveHostPin(endpoint: String, fingerprint: String) = setupStore.savePin(endpoint, fingerprint)

    /**
     * Opens a Wi-Fi-bound socket to the router and hands it to Rust, which runs
     * the setup over SSH. While the job runs, everything else this process opens
     * (the package proxy) goes over mobile data; [routerSetupSnapshot] lets go
     * once the job leaves its working states.
     */
    @JvmStatic fun routerSetupStart(host: String, port: Int, requestJson: String) {
        val input = SetupInput.parse(host, port, requestJson)
        val request = input.request.toString()
        val token = synchronized(setupLock) {
            check(lease.acquire()) { "Disconnect the bridge before setup" }
            ++generation
        }
        var active: Socket? = null
        var handedOff = false
        try {
            val core = native ?: NativeBridge().also { native = it } // load symbols before creating a descriptor
            val cm = context().getSystemService(ConnectivityManager::class.java)
            val wifi = NetworkBinder(cm).wifiNetwork() ?: error("No Wi-Fi network")
            active = wifi.socketFactory.createSocket()
            synchronized(setupLock) { check(generation == token); socket = active }
            val address = wifi.getAllByName(input.host).firstOrNull { it is Inet4Address } ?: error("No IPv4 router address")
            active.connect(InetSocketAddress(address, input.port), 15_000)
            synchronized(setupLock) {
                check(generation == token)
                // dup() gives Rust an independent descriptor on every API level. pfd.close()
                // closes only the PFD's own descriptor: a duplicate on >=Q (so the socket is
                // closed separately); the socket's own on <Q (so the socket is retained).
                val pfd = ParcelFileDescriptor.fromSocket(active)
                val fd = pfd.dup().detachFd()
                pfd.close()
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) active.close() else retained[fd] = active
                handedOff = true
                bindCellular(cm)
                try { core.routerSetup(request, fd) } catch (e: Throwable) { releaseCellular(cm); throw e }
            }
        } catch (e: Throwable) {
            synchronized(setupLock) { if (generation == token) lease.close() }
            throw IllegalStateException("SSH connection failed. Check Wi-Fi, router address and port, then retry.")
        } finally {
            // Only close the socket if Rust never received its descriptor.
            if (!handedOff) { try { active?.close() } catch (_: Exception) {} }
            synchronized(setupLock) { if (generation == token) socket = null }
        }
    }

    @JvmStatic fun routerSetupSnapshot(): String {
        val snapshot = native?.routerSetupSnapshot() ?: "{\"state\":\"idle\",\"logs\":[]}"
        // The job is over (or paused for the user) once it leaves its running states.
        if (!isRunning(snapshot)) releaseCellular(context().getSystemService(ConnectivityManager::class.java))
        return snapshot
    }

    @JvmStatic fun routerSetupCancel() {
        val cm = context().getSystemService(ConnectivityManager::class.java)
        synchronized(setupLock) {
            releaseCellular(cm)
            generation++
            try { socket?.close() } catch (_: Exception) {}
            socket = null
            try { native?.cancelRouterSetup() } catch (_: LinkageError) {} finally { lease.close() }
        }
    }

    private fun bindCellular(cm: ConnectivityManager) = synchronized(setupLock) {
        val binder = NetworkBinder(cm)
        val cellular = binder.cellularNetwork() ?: return@synchronized
        cellularBound = binder.bindProcess(cellular)
    }

    private fun releaseCellular(cm: ConnectivityManager) = synchronized(setupLock) {
        if (cellularBound) { cm.bindProcessToNetwork(null); cellularBound = false }
    }

    // ---- connection test -------------------------------------------------

    @JvmStatic fun testConnection(configJson: String) {
        check(BridgeController.tryBeginConnectionTest()) { "Disconnect the bridge before testing" }
        try {
            val core = NativeBridge() // load before transferring a descriptor
            val cm = context().getSystemService(ConnectivityManager::class.java)
            val binder = NetworkBinder(cm)
            val wifi = binder.wifiNetwork() ?: throw IllegalStateException("No Wi-Fi network available")
            core.testConnection(configJson, binder.bindWifiSocket(wifi))
        } finally {
            BridgeController.endConnectionTest()
        }
    }
}
