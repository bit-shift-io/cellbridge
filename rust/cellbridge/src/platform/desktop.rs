//! A Linux phone or desktop: settings in a file, the kernel bridge through
//! systemd, and router setup run by the core in this process.

use super::Platform;
use cellbridge_core::linux_bridge::{LinuxBridge, SetupFiles, SystemRunner, default_config_dir, wifi_gateway};
use cellbridge_core::settings::{FileBackend, SettingsStore};
use cellbridge_core::{BridgeConfig, BridgeStatus, Stats};
use std::path::PathBuf;

pub struct DesktopPlatform {
    settings: SettingsStore<FileBackend>,
    bridge: LinuxBridge,
    files: SetupFiles,
}

/// `$XDG_DATA_HOME/cellbridge` (the app support directory the earlier app used).
fn support_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("dev.cellbridge.cellbridge")
}

impl DesktopPlatform {
    pub fn new() -> Self {
        Self {
            settings: SettingsStore::new(FileBackend::new(support_dir())),
            bridge: LinuxBridge::for_current_user(),
            files: SetupFiles::new(&default_config_dir(), Box::new(SystemRunner)),
        }
    }
}

impl Default for DesktopPlatform {
    fn default() -> Self { Self::new() }
}

impl Platform for DesktopPlatform {
    fn load_config(&self) -> Result<Option<BridgeConfig>, String> { self.settings.load() }
    fn save_config(&self, config: &BridgeConfig) -> Result<(), String> { self.settings.save(config) }
    fn home_wifi(&self) -> Result<String, String> { self.settings.home_wifi() }
    fn save_home_wifi(&self, patterns: &str) -> Result<(), String> { self.settings.save_home_wifi(patterns) }

    fn wifi_permission(&self) -> Option<String> { None }
    fn request_wifi_permission(&self) {}
    fn can_open_wifi_settings(&self) -> bool { false }
    fn open_wifi_settings(&self) {}
    fn open_app_settings(&self) {}

    fn bridge_start(&self, config: &BridgeConfig) -> Result<(), String> { self.bridge.start(config) }
    fn bridge_stop(&self) -> Result<(), String> { self.bridge.stop() }
    fn bridge_state(&self) -> (BridgeStatus, Stats) {
        let reading = self.bridge.read();
        (reading.status, reading.stats)
    }

    fn router_gateway(&self) -> Option<String> {
        let output = std::process::Command::new("ip").args(["-4", "route", "show", "default"]).output().ok()?;
        wifi_gateway(&String::from_utf8_lossy(&output.stdout))
    }
    fn identity(&self) -> Option<String> { self.files.identity() }
    fn save_identity(&self, key: &str) -> Result<(), String> { self.files.save_identity(key) }
    fn host_pin(&self, endpoint: &str) -> Option<String> { self.files.host_pin(endpoint) }
    fn save_host_pin(&self, endpoint: &str, fingerprint: &str) -> Result<(), String> { self.files.save_host_pin(endpoint, fingerprint) }
    fn router_setup_start(&self, host: &str, port: u16, request_json: &str) -> Result<(), String> {
        cellbridge_core::start_router_setup(host.into(), port, request_json.into())
    }
    fn router_setup_snapshot(&self) -> String { cellbridge_core::router_setup_snapshot() }
    fn router_setup_cancel(&self) { cellbridge_core::cancel_router_setup() }

    fn can_test_connection(&self) -> bool { false }
    fn test_connection(&self, _config: &BridgeConfig) -> Result<(), String> {
        Err("The connection test is only available on Android.".into())
    }
    fn diagnostics_json(&self) -> Option<String> { None }
    fn device_name(&self) -> Option<String> {
        std::env::var("HOSTNAME").ok().filter(|h| !h.is_empty())
            .or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|h| h.trim().to_string()).filter(|h| !h.is_empty()))
    }
    fn cellular_control(&self) -> String { String::new() }
    fn battery_settings(&self) {}
}
