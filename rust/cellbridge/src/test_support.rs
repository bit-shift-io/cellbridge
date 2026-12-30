//! A scripted `Platform` for tests of `update`.

use crate::platform::Platform;
use cellbridge_core::{BridgeConfig, BridgeState, BridgeStatus, Stats};
use std::sync::Mutex;

pub const KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
pub const PEER: &str = "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB=";

pub fn config() -> BridgeConfig {
    BridgeConfig { private_key: KEY.into(), address: "10.7.0.2/24".into(), peer_public_key: PEER.into(),
        preshared_key: None, endpoint: "192.168.1.1:51820".into(), mtu: 1420 }
}

pub struct Fake {
    pub config: Mutex<Option<BridgeConfig>>,
    pub home_wifi: Mutex<String>,
    pub permission: Mutex<Option<String>>,
    pub status: Mutex<(BridgeStatus, Stats)>,
    pub start_result: Mutex<Result<(), String>>,
    pub snapshot: Mutex<String>,
    pub calls: Mutex<Vec<String>>,
    pub identity: Mutex<Option<String>>,
    pub pins: Mutex<Vec<(String, String)>>,
    pub diagnostics: Mutex<Option<String>>,
    pub can_wifi: bool,
}

impl Fake {
    pub fn new() -> Self {
        Self {
            config: Mutex::new(None), home_wifi: Mutex::new("spud*".into()), permission: Mutex::new(None),
            status: Mutex::new((BridgeStatus { state: BridgeState::Idle, error: None }, Stats::default())),
            start_result: Mutex::new(Ok(())), snapshot: Mutex::new(r#"{"state":"idle","logs":[]}"#.into()),
            calls: Mutex::new(vec![]), identity: Mutex::new(None), pins: Mutex::new(vec![]),
            diagnostics: Mutex::new(None), can_wifi: true,
        }
    }
    pub fn with_config() -> Self { let f = Self::new(); *f.config.lock().unwrap() = Some(config()); f }
    pub fn diagnostics_json_for_test(&self) -> Option<String> { self.diagnostics.lock().unwrap().clone() }
    pub fn wifi_permission_for_test(&self) -> Option<String> { self.permission.lock().unwrap().clone() }
    pub fn called(&self, name: &str) -> bool { self.calls.lock().unwrap().iter().any(|c| c.starts_with(name)) }
    pub fn set_state(&self, state: BridgeState, error: Option<&str>) {
        self.status.lock().unwrap().0 = BridgeStatus { state, error: error.map(str::to_string) };
    }
    fn log(&self, what: &str) { self.calls.lock().unwrap().push(what.to_string()); }
}

impl Platform for Fake {
    fn load_config(&self) -> Result<Option<BridgeConfig>, String> { Ok(self.config.lock().unwrap().clone()) }
    fn save_config(&self, c: &BridgeConfig) -> Result<(), String> { self.log("save_config"); *self.config.lock().unwrap() = Some(c.clone()); Ok(()) }
    fn home_wifi(&self) -> Result<String, String> { Ok(self.home_wifi.lock().unwrap().clone()) }
    fn save_home_wifi(&self, p: &str) -> Result<(), String> { self.log(&format!("save_home_wifi:{p}")); *self.home_wifi.lock().unwrap() = p.into(); Ok(()) }
    fn wifi_permission(&self) -> Option<String> { self.permission.lock().unwrap().clone() }
    fn request_wifi_permission(&self) { self.log("request_wifi_permission") }
    fn can_open_wifi_settings(&self) -> bool { self.can_wifi }
    fn open_wifi_settings(&self) { self.log("open_wifi_settings") }
    fn open_app_settings(&self) { self.log("open_app_settings") }
    fn bridge_start(&self, _: &BridgeConfig) -> Result<(), String> { self.log("bridge_start"); self.start_result.lock().unwrap().clone() }
    fn bridge_stop(&self) -> Result<(), String> { self.log("bridge_stop"); Ok(()) }
    fn bridge_state(&self) -> (BridgeStatus, Stats) { self.status.lock().unwrap().clone() }
    fn router_gateway(&self) -> Option<String> { Some("192.168.8.1".into()) }
    fn identity(&self) -> Option<String> { self.identity.lock().unwrap().clone() }
    fn save_identity(&self, k: &str) -> Result<(), String> { *self.identity.lock().unwrap() = Some(k.into()); Ok(()) }
    fn host_pin(&self, e: &str) -> Option<String> { self.pins.lock().unwrap().iter().find(|(k, _)| k == e).map(|(_, v)| v.clone()) }
    fn save_host_pin(&self, e: &str, f: &str) -> Result<(), String> { self.pins.lock().unwrap().push((e.into(), f.into())); Ok(()) }
    fn router_setup_start(&self, host: &str, port: u16, json: &str) -> Result<(), String> { self.log(&format!("router_setup_start:{host}:{port}:{json}")); Ok(()) }
    fn router_setup_snapshot(&self) -> String { self.snapshot.lock().unwrap().clone() }
    fn router_setup_cancel(&self) { self.log("router_setup_cancel") }
    fn can_test_connection(&self) -> bool { true }
    fn test_connection(&self, _: &BridgeConfig) -> Result<(), String> { self.log("test_connection"); Ok(()) }
    fn diagnostics_json(&self) -> Option<String> { self.diagnostics.lock().unwrap().clone() }
    fn device_name(&self) -> Option<String> { Some("Pixel 8".into()) }
    fn cellular_control(&self) -> String { "203.0.113.9".into() }
    fn battery_settings(&self) { self.log("battery_settings") }
}
