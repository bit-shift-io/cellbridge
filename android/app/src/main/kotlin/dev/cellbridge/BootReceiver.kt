package dev.cellbridge

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/**
 * Starts the bridge when the phone boots or the app is updated, if it is configured.
 *
 * An update kills the app's process and Android does not restart a foreground
 * service afterwards, so without [Intent.ACTION_MY_PACKAGE_REPLACED] the bridge
 * (and the LAN's internet) stays down until someone opens the app. Both
 * broadcasts are exempt from the background foreground-service start limits.
 */
class BootReceiver(private val store: (Context) -> ConfigStore = { EncryptedConfigStore(it) }) : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action !in STARTING_ACTIONS) return
        try {
            if (store(context).read() != null) BridgeService.start(context)
        } catch (_: Exception) {
            android.util.Log.e("CellBridge", "Boot configuration unavailable")
        }
    }

    private companion object {
        val STARTING_ACTIONS = setOf(Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED)
    }
}
