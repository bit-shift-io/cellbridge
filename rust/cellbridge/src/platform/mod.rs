//! Everything the app needs from the operating system, behind one trait. The
//! screens never touch a file, a service or JNI; they ask the `Platform`.

use cellbridge_core::{BridgeConfig, BridgeStatus, Stats};

pub mod android;
#[cfg(target_os = "android")]
mod jni_host;
pub mod desktop;

/// All methods block briefly; the app calls the slow ones off the UI thread.
pub trait Platform: Send + Sync + 'static {
    fn load_config(&self) -> Result<Option<BridgeConfig>, String>;
    fn save_config(&self, config: &BridgeConfig) -> Result<(), String>;
    fn home_wifi(&self) -> Result<String, String>;
    fn save_home_wifi(&self, patterns: &str) -> Result<(), String>;

    /// `None` where no permission is needed (desktop); otherwise `"ready"` or
    /// what is missing, in words.
    fn wifi_permission(&self) -> Option<String>;
    fn request_wifi_permission(&self);
    fn can_open_wifi_settings(&self) -> bool;
    fn open_wifi_settings(&self);
    fn open_app_settings(&self);

    fn bridge_start(&self, config: &BridgeConfig) -> Result<(), String>;
    fn bridge_stop(&self) -> Result<(), String>;
    fn bridge_state(&self) -> (BridgeStatus, Stats);

    /// The Wi-Fi router's address if the system knows it; the core decides what to prefill.
    fn router_gateway(&self) -> Option<String>;
    fn identity(&self) -> Option<String>;
    fn save_identity(&self, key: &str) -> Result<(), String>;
    fn host_pin(&self, endpoint: &str) -> Option<String>;
    fn save_host_pin(&self, endpoint: &str, fingerprint: &str) -> Result<(), String>;
    fn router_setup_start(&self, host: &str, port: u16, request_json: &str) -> Result<(), String>;
    fn router_setup_snapshot(&self) -> String;
    fn router_setup_cancel(&self);

    fn can_test_connection(&self) -> bool;
    fn test_connection(&self, config: &BridgeConfig) -> Result<(), String>;

    /// A technical report for the Diagnostics page; `None` hides the page.
    fn diagnostics_json(&self) -> Option<String>;
    /// This device's own name ("Pixel 8"), shown beside its slot on the router. `None` if unknown.
    fn device_name(&self) -> Option<String>;
    fn cellular_control(&self) -> String;
    fn battery_settings(&self);
}

/// The platform for this build: Android over JNI, otherwise the desktop one.
pub fn current() -> std::sync::Arc<dyn Platform> {
    #[cfg(target_os = "android")]
    {
        std::sync::Arc::new(android::AndroidPlatform::new(jni_host::JniHost))
    }
    #[cfg(not(target_os = "android"))]
    {
        std::sync::Arc::new(desktop::DesktopPlatform::new())
    }
}
