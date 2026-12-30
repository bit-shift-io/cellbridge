package dev.cellbridge.cellbridge

import android.os.Bundle
import dev.cellbridge.BridgeService
import dev.cellbridge.CellBridgeBridge
import io.github.santuzius.icedandroid.IcedActivity

/** The iced window. The bridge service and tile run without it. */
class MainActivity : IcedActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        // Before super: the Rust side may call the bridge as soon as it starts.
        CellBridgeBridge.attach(this)
        super.onCreate(savedInstanceState)
    }

    override fun onResume() {
        super.onResume()
        CellBridgeBridge.attach(this)
        BridgeService.refreshIfRunning()
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        BridgeService.refreshIfRunning()
    }
}
