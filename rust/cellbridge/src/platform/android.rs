//! Android: the Kotlin `CellBridgeBridge` object does the OS work; this maps
//! its answers (strings and JSON) to the `Platform` the screens use. The JNI
//! itself sits behind `Host`, so the mapping is tested without a phone.

use super::Platform;
use cellbridge_core::settings::{decode, encode, first_error};
use cellbridge_core::{BridgeConfig, BridgeState, BridgeStatus, Stats};
use serde_json::Value;

/// An argument to a bridge method.
pub enum Arg<'a> { Str(&'a str), Int(i32) }

/// Calls static methods on `dev.cellbridge.CellBridgeBridge`. Errors carry the
/// Kotlin exception's message.
pub trait Host: Send + Sync + 'static {
    fn void(&self, method: &str, args: &[Arg]) -> Result<(), String>;
    /// A method returning a nullable `String`.
    fn string(&self, method: &str, args: &[Arg]) -> Result<Option<String>, String>;
}

pub struct AndroidPlatform<H: Host> { host: H }

impl<H: Host> AndroidPlatform<H> {
    pub fn new(host: H) -> Self { Self { host } }

    fn text(&self, method: &str, args: &[Arg]) -> Result<String, String> {
        self.host.string(method, args).map(Option::unwrap_or_default)
    }
}

const IDLE_SETUP: &str = r#"{"state":"idle","logs":[]}"#;

/// The service's status JSON as a status and counters. Anything unreadable is
/// an error the person can see rather than a silent idle.
pub fn parse_snapshot(json: &str) -> (BridgeStatus, Stats) {
    let Ok(value) = serde_json::from_str::<Value>(json) else {
        return (BridgeStatus { state: BridgeState::Error, error: Some("Could not read Android service state".into()) }, Stats::default());
    };
    let state = match value["state"].as_str() {
        Some("connecting") => BridgeState::Connecting,
        Some("connected") => BridgeState::Connected,
        Some("error") => BridgeState::Error,
        _ => BridgeState::Idle,
    };
    let number = |key: &str| value[key].as_u64().unwrap_or(0);
    let stats = Stats {
        tx_bytes: number("txBytes"), rx_bytes: number("rxBytes"), active_flows: number("activeFlows") as usize,
        tx_bytes_per_sec: number("txBytesPerSec"), rx_bytes_per_sec: number("rxBytesPerSec"),
    };
    (BridgeStatus { state, error: value["error"].as_str().filter(|e| !e.is_empty()).map(str::to_string) }, stats)
}

impl<H: Host> Platform for AndroidPlatform<H> {
    fn load_config(&self) -> Result<Option<BridgeConfig>, String> {
        let Some(json) = self.host.string("loadConfigJson", &[])? else { return Ok(None) };
        match serde_json::from_str::<Value>(&json) {
            Ok(Value::Object(record)) => decode(&record).map(Some),
            _ => Err("settings record is not valid".into()),
        }
    }

    fn save_config(&self, config: &BridgeConfig) -> Result<(), String> {
        if let Some(error) = first_error(config) { return Err(error); }
        self.host.void("saveConfigJson", &[Arg::Str(&Value::Object(encode(config)).to_string())])
    }

    fn home_wifi(&self) -> Result<String, String> { self.text("homeWifi", &[]) }
    fn save_home_wifi(&self, patterns: &str) -> Result<(), String> { self.host.void("saveHomeWifi", &[Arg::Str(patterns)]) }

    fn wifi_permission(&self) -> Option<String> {
        Some(self.text("wifiPermissionStatus", &[]).unwrap_or_else(|_| "unknown".into()))
    }
    fn request_wifi_permission(&self) { let _ = self.host.void("requestWifiPermission", &[]); }
    fn can_open_wifi_settings(&self) -> bool { true }
    fn open_wifi_settings(&self) { let _ = self.host.void("openWifiSettings", &[]); }
    fn open_app_settings(&self) { let _ = self.host.void("openAppSettings", &[]); }

    // The service reads the saved configuration itself, so start needs no argument.
    fn bridge_start(&self, _config: &BridgeConfig) -> Result<(), String> { self.host.void("startBridge", &[]) }
    fn bridge_stop(&self) -> Result<(), String> { self.host.void("stopBridge", &[]) }
    fn bridge_state(&self) -> (BridgeStatus, Stats) {
        match self.host.string("snapshotJson", &[]) {
            Ok(Some(json)) => parse_snapshot(&json),
            _ => parse_snapshot("not json"),
        }
    }

    fn router_gateway(&self) -> Option<String> { self.host.string("wifiGateway", &[]).ok().flatten() }
    fn identity(&self) -> Option<String> { self.host.string("identity", &[]).ok().flatten() }
    fn save_identity(&self, key: &str) -> Result<(), String> { self.host.void("saveIdentity", &[Arg::Str(key)]) }
    fn host_pin(&self, endpoint: &str) -> Option<String> { self.host.string("hostPin", &[Arg::Str(endpoint)]).ok().flatten() }
    fn save_host_pin(&self, endpoint: &str, fingerprint: &str) -> Result<(), String> {
        self.host.void("saveHostPin", &[Arg::Str(endpoint), Arg::Str(fingerprint)])
    }
    fn router_setup_start(&self, host: &str, port: u16, request_json: &str) -> Result<(), String> {
        self.host.void("routerSetupStart", &[Arg::Str(host), Arg::Int(i32::from(port)), Arg::Str(request_json)])
    }
    fn router_setup_snapshot(&self) -> String {
        self.host.string("routerSetupSnapshot", &[]).ok().flatten().unwrap_or_else(|| IDLE_SETUP.into())
    }
    fn router_setup_cancel(&self) { let _ = self.host.void("routerSetupCancel", &[]); }

    fn can_test_connection(&self) -> bool { true }
    fn test_connection(&self, config: &BridgeConfig) -> Result<(), String> {
        let json = serde_json::to_string(config).map_err(|_| "Invalid configuration".to_string())?;
        self.host.void("testConnection", &[Arg::Str(&json)])
    }

    fn diagnostics_json(&self) -> Option<String> { self.host.string("diagnosticsJson", &[]).ok().flatten() }
    fn device_name(&self) -> Option<String> { self.host.string("deviceName", &[]).ok().flatten().filter(|n| !n.is_empty()) }
    fn cellular_control(&self) -> String {
        self.text("cellularControl", &[]).unwrap_or_else(|_| "Cellular control request failed".into())
    }
    fn battery_settings(&self) { let _ = self.host.void("batterySettings", &[]); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{KEY, config};
    use std::sync::Mutex;

    #[derive(Default)]
    struct Script { calls: Mutex<Vec<String>>, reply: Mutex<Option<String>>, fail: Mutex<Option<String>> }

    impl Host for &'static Script {
        fn void(&self, method: &str, args: &[Arg]) -> Result<(), String> {
            let rendered: Vec<String> = args.iter().map(|a| match a { Arg::Str(s) => (*s).to_string(), Arg::Int(i) => i.to_string() }).collect();
            self.calls.lock().unwrap().push(format!("{method}({})", rendered.join(",")));
            match self.fail.lock().unwrap().clone() { Some(e) => Err(e), None => Ok(()) }
        }
        fn string(&self, method: &str, args: &[Arg]) -> Result<Option<String>, String> {
            self.void(method, args)?;
            Ok(self.reply.lock().unwrap().clone())
        }
    }

    fn platform(reply: Option<&str>) -> (AndroidPlatform<&'static Script>, &'static Script) {
        let script: &'static Script = Box::leak(Box::default());
        *script.reply.lock().unwrap() = reply.map(str::to_string);
        (AndroidPlatform::new(script), script)
    }

    #[test]
    fn the_service_snapshot_maps_to_status_and_counters() {
        let (status, stats) = parse_snapshot(r#"{"state":"connected","txBytes":10,"rxBytes":20,"activeFlows":3,"txBytesPerSec":4,"rxBytesPerSec":5}"#);
        assert_eq!(status, BridgeStatus { state: BridgeState::Connected, error: None });
        assert_eq!((stats.tx_bytes, stats.rx_bytes, stats.active_flows, stats.tx_bytes_per_sec, stats.rx_bytes_per_sec), (10, 20, 3, 4, 5));
        let (status, _) = parse_snapshot(r#"{"state":"error","error":"Waiting for home Wi-Fi"}"#);
        assert_eq!(status.error.as_deref(), Some("Waiting for home Wi-Fi"));
        assert_eq!(parse_snapshot(r#"{"state":"idle"}"#).0.state, BridgeState::Idle);
    }

    #[test]
    fn an_unreadable_snapshot_is_an_error_not_idle() {
        let (status, _) = parse_snapshot("garbage");
        assert_eq!(status.state, BridgeState::Error);
        assert_eq!(status.error.as_deref(), Some("Could not read Android service state"));
    }

    #[test]
    fn a_saved_record_with_the_existing_keys_loads() {
        let record = serde_json::json!({"privateKey":KEY,"address":"10.7.0.2/24","peerPublicKey":KEY,"endpoint":"1.2.3.4:51820","mtu":1420}).to_string();
        let (p, _) = platform(Some(&record));
        let loaded = p.load_config().unwrap().unwrap();
        assert_eq!((loaded.endpoint.as_str(), loaded.mtu), ("1.2.3.4:51820", 1420));
        let (p, _) = platform(None);
        assert!(p.load_config().unwrap().is_none());
    }

    #[test]
    fn saving_sends_the_existing_key_names_and_refuses_an_invalid_config() {
        let (p, script) = platform(None);
        p.save_config(&config()).unwrap();
        let call = script.calls.lock().unwrap()[0].clone();
        assert!(call.starts_with("saveConfigJson("));
        for key in ["privateKey", "address", "peerPublicKey", "endpoint", "mtu"] { assert!(call.contains(key), "{key}"); }
        assert!(!call.contains("presharedKey"));
        let mut bad = config();
        bad.endpoint = "nope".into();
        assert!(p.save_config(&bad).is_err());
        assert_eq!(script.calls.lock().unwrap().len(), 1, "nothing was sent for the invalid one");
    }

    #[test]
    fn a_failing_service_start_carries_kotlins_message() {
        let (p, script) = platform(None);
        *script.fail.lock().unwrap() = Some("Native service operation failed; check diagnostics".into());
        assert_eq!(p.bridge_start(&config()).unwrap_err(), "Native service operation failed; check diagnostics");
    }

    #[test]
    fn router_setup_passes_the_port_as_a_number_and_defaults_to_idle() {
        let (p, script) = platform(None);
        p.router_setup_start("192.168.1.1", 22, "{}").unwrap();
        assert_eq!(script.calls.lock().unwrap()[0], "routerSetupStart(192.168.1.1,22,{})");
        assert_eq!(p.router_setup_snapshot(), IDLE_SETUP);
        *script.fail.lock().unwrap() = Some("x".into());
        assert_eq!(p.router_setup_snapshot(), IDLE_SETUP);
    }

    #[test]
    fn the_permission_is_always_reported_on_android() {
        let (p, _) = platform(Some("ready"));
        assert_eq!(p.wifi_permission().as_deref(), Some("ready"));
        assert!(p.can_open_wifi_settings() && p.can_test_connection());
    }
}
