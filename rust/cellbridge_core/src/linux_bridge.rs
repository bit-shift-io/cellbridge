//! The bridge on a Linux phone: the system service `cellbridge-linux@USER`
//! (see `linux/system`) does the work in the kernel. This is the app's side of
//! it: write the configuration where the service reads it, start and stop the
//! user's unit, and read the status file the service writes every two seconds.

use crate::config::BridgeConfig;
use crate::stats::{BridgeState, BridgeStatus, Stats};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Runs a program and returns its exit code and stderr. A trait so tests need
/// neither `systemctl` nor `chmod`.
pub trait Runner: Send + Sync {
    fn run(&self, program: &str, args: &[&str]) -> Result<(i32, String), String>;
}

pub struct SystemRunner;

impl Runner for SystemRunner {
    fn run(&self, program: &str, args: &[&str]) -> Result<(i32, String), String> {
        let output = std::process::Command::new(program).args(args).output().map_err(|e| format!("could not run {program}: {e}"))?;
        Ok((output.status.code().unwrap_or(-1), String::from_utf8_lossy(&output.stderr).into_owned()))
    }
}

/// A status older than this means the service is not running.
const STALE_SECONDS: u64 = 10;

pub const DEFAULT_STATUS_PATH: &str = "/run/cellbridge/status.json";

/// `$XDG_CONFIG_HOME/cellbridge`, else `$HOME/.config/cellbridge`.
pub fn default_config_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("cellbridge")
}

pub struct LinuxBridge {
    user: String,
    config_dir: PathBuf,
    status_path: PathBuf,
    runner: Box<dyn Runner>,
    last: Mutex<Option<Last>>,
}

#[derive(Clone, Copy)]
struct Last { rx: u64, tx: u64, at_ms: u64 }

/// What a status read produced.
pub struct Reading { pub status: BridgeStatus, pub stats: Stats, pub egress: String }

impl LinuxBridge {
    pub fn new(user: String, config_dir: PathBuf, status_path: PathBuf, runner: Box<dyn Runner>) -> Self {
        Self { user, config_dir, status_path, runner, last: Mutex::new(None) }
    }

    /// For the current user, the default folders and the real `systemctl`.
    pub fn for_current_user() -> Self {
        let user = std::env::var("USER").unwrap_or_default();
        Self::new(user, default_config_dir(), PathBuf::from(DEFAULT_STATUS_PATH), Box::new(SystemRunner))
    }

    pub fn unit(&self) -> String { format!("cellbridge-linux@{}.service", self.user) }

    /// The configuration as the service reads it: a flat JSON object.
    pub fn encode_config(config: &BridgeConfig) -> String {
        serde_json::json!({
            "address": config.address,
            "peerPublicKey": config.peer_public_key,
            "presharedKey": config.preshared_key.clone().unwrap_or_default(),
            "endpoint": config.endpoint,
            "mtu": config.mtu,
            "privateKey": config.private_key,
        }).to_string()
    }

    /// Reads the status file at `now_ms` (milliseconds since the epoch).
    pub fn read_at(&self, now_ms: u64) -> Reading {
        let idle = || Reading { status: BridgeStatus { state: BridgeState::Idle, error: None }, stats: Stats::default(), egress: String::new() };
        let parsed = std::fs::read_to_string(&self.status_path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        let Some(s) = parsed.filter(|s| s.get("time").and_then(Value::as_u64).is_some_and(|t| now_ms.saturating_sub(t * 1000) <= STALE_SECONDS * 1000)) else {
            *last = None;
            return idle();
        };
        let state = match s["state"].as_str() { Some("connected") => BridgeState::Connected, Some("error") => BridgeState::Error, _ => BridgeState::Connecting };
        let error = s["error"].as_str().filter(|e| !e.is_empty()).map(str::to_string);
        let rx = s["rxBytes"].as_u64().unwrap_or(0);
        let tx = s["txBytes"].as_u64().unwrap_or(0);
        let (mut rx_rate, mut tx_rate) = (0, 0);
        if let Some(prev) = *last
            && rx >= prev.rx && tx >= prev.tx && now_ms > prev.at_ms
        {
            let ms = now_ms - prev.at_ms;
            rx_rate = (rx - prev.rx) * 1000 / ms;
            tx_rate = (tx - prev.tx) * 1000 / ms;
        }
        if last.is_none_or(|p| rx != p.rx || tx != p.tx) { *last = Some(Last { rx, tx, at_ms: now_ms }); }
        // The tunnel's counters: what the router sent is the uplink.
        let stats = Stats { tx_bytes: rx, rx_bytes: tx, active_flows: 0, tx_bytes_per_sec: rx_rate, rx_bytes_per_sec: tx_rate };
        Reading { status: BridgeStatus { state, error }, stats, egress: s["egress"].as_str().unwrap_or_default().to_string() }
    }

    pub fn read(&self) -> Reading {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        self.read_at(now)
    }

    pub fn start(&self, config: &BridgeConfig) -> Result<(), String> {
        std::fs::create_dir_all(&self.config_dir).map_err(|_| "could not create the settings folder")?;
        let file = self.config_dir.join("phone.conf");
        // Owner-only before the private key is written into it.
        std::fs::write(&file, "").map_err(|_| "could not write the phone configuration")?;
        self.runner.run("chmod", &["600", &file.to_string_lossy()])?;
        std::fs::write(&file, format!("{}\n", Self::encode_config(config))).map_err(|_| "could not write the phone configuration")?;
        std::fs::write(self.config_dir.join("enabled"), "").map_err(|_| "could not mark the bridge on")?;
        self.systemctl("restart")
    }

    pub fn stop(&self) -> Result<(), String> {
        let _ = std::fs::remove_file(self.config_dir.join("enabled"));
        self.systemctl("stop")
    }

    fn systemctl(&self, verb: &str) -> Result<(), String> {
        let unit = self.unit();
        let (code, stderr) = self.runner.run("systemctl", &[verb, &unit])?;
        if code != 0 { return Err(format!("systemctl {verb} {unit} failed: {}", stderr.trim())); }
        Ok(())
    }
}

/// The first IPv4 default route through a gateway (the Wi-Fi router's, since
/// mobile data's routes have none), from `ip -4 route show default` text.
pub fn wifi_gateway(routes: &str) -> Option<String> {
    routes.lines().find_map(|line| {
        let rest = line.trim_start().strip_prefix("default via ")?;
        let ip = rest.split_whitespace().next()?;
        let octets: Vec<&str> = ip.split('.').collect();
        (octets.len() == 4 && octets.iter().all(|o| !o.is_empty() && o.bytes().all(|b| b.is_ascii_digit()))).then(|| ip.to_string())
    })
}

/// The phone's router-setup identity and the pinned host keys, in one
/// owner-only file beside the bridge's configuration.
pub struct SetupFiles { path: PathBuf, runner: Box<dyn Runner> }

impl SetupFiles {
    pub fn new(config_dir: &Path, runner: Box<dyn Runner>) -> Self { Self { path: config_dir.join("router-setup.json"), runner } }

    fn load(&self) -> serde_json::Map<String, Value> {
        std::fs::read_to_string(&self.path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| if let Value::Object(m) = v { Some(m) } else { None }).unwrap_or_default()
    }

    fn save(&self, value: serde_json::Map<String, Value>) -> Result<(), String> {
        if let Some(parent) = self.path.parent() { std::fs::create_dir_all(parent).map_err(|_| "could not create the settings folder")?; }
        if !self.path.exists() { std::fs::write(&self.path, "").map_err(|_| "could not write the setup file")?; }
        self.runner.run("chmod", &["600", &self.path.to_string_lossy()])?;
        std::fs::write(&self.path, Value::Object(value).to_string()).map_err(|_| "could not write the setup file".into())
    }

    pub fn identity(&self) -> Option<String> { self.load().get("phonePrivateKey").and_then(Value::as_str).map(str::to_string) }

    pub fn save_identity(&self, key: &str) -> Result<(), String> {
        let mut value = self.load();
        value.insert("phonePrivateKey".into(), key.into());
        self.save(value)
    }

    pub fn host_pin(&self, endpoint: &str) -> Option<String> {
        self.load().get("hostPins")?.get(endpoint)?.as_str().map(str::to_string)
    }

    pub fn save_host_pin(&self, endpoint: &str, fingerprint: &str) -> Result<(), String> {
        let mut value = self.load();
        let mut pins = value.get("hostPins").and_then(Value::as_object).cloned().unwrap_or_default();
        pins.insert(endpoint.into(), fingerprint.into());
        value.insert("hostPins".into(), Value::Object(pins));
        self.save(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    struct Fake { commands: Arc<Mutex<Vec<Vec<String>>>>, code: i32 }
    impl Runner for Fake {
        fn run(&self, program: &str, args: &[&str]) -> Result<(i32, String), String> {
            let mut command = vec![program.to_string()];
            command.extend(args.iter().map(|a| a.to_string()));
            self.commands.lock().unwrap().push(command);
            Ok((self.code, if self.code == 0 { String::new() } else { "denied".into() }))
        }
    }

    const NOW: u64 = 1_800_000_000_000;

    struct Rig { dir: PathBuf, bridge: LinuxBridge, commands: Arc<Mutex<Vec<Vec<String>>>> }

    fn rig(name: &str, code: i32) -> Rig {
        let dir = std::env::temp_dir().join(format!("cb-linux-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let commands = Arc::new(Mutex::new(Vec::new()));
        let bridge = LinuxBridge::new("phone".into(), dir.clone(), dir.join("status.json"), Box::new(Fake { commands: commands.clone(), code }));
        Rig { dir, bridge, commands }
    }

    fn status(rig: &Rig, state: &str, rx: u64, tx: u64, error: &str, at_ms: u64) {
        std::fs::write(rig.dir.join("status.json"), serde_json::json!({
            "state": state, "error": error, "rxBytes": rx, "txBytes": tx, "egress": "clat", "time": at_ms / 1000 }).to_string()).unwrap();
    }

    fn config() -> BridgeConfig {
        BridgeConfig { private_key: "cHJpdmF0ZQ==".into(), address: "10.10.10.2/24".into(), peer_public_key: "cGVlcg==".into(),
            preshared_key: None, endpoint: "192.168.8.1:51820".into(), mtu: 1420 }
    }

    #[test]
    fn no_status_file_is_idle() {
        let r = rig("none", 0);
        assert_eq!(r.bridge.read_at(NOW).status.state, BridgeState::Idle);
    }

    #[test]
    fn reads_the_state_reason_and_path() {
        let r = rig("state", 0);
        status(&r, "connected", 0, 0, "", NOW);
        let reading = r.bridge.read_at(NOW);
        assert_eq!(reading.status, BridgeStatus { state: BridgeState::Connected, error: None });
        assert_eq!(reading.egress, "clat");
        status(&r, "error", 0, 0, "no mobile data", NOW);
        assert_eq!(r.bridge.read_at(NOW).status, BridgeStatus { state: BridgeState::Error, error: Some("no mobile data".into()) });
    }

    #[test]
    fn a_stale_status_is_idle() {
        let r = rig("stale", 0);
        status(&r, "connected", 0, 0, "", NOW);
        assert_eq!(r.bridge.read_at(NOW + 30_000).status.state, BridgeState::Idle);
    }

    #[test]
    fn a_status_that_is_not_json_is_idle() {
        let r = rig("junk", 0);
        std::fs::write(r.dir.join("status.json"), "oops").unwrap();
        assert_eq!(r.bridge.read_at(NOW).status.state, BridgeState::Idle);
    }

    #[test]
    fn the_routers_bytes_are_the_uplink_and_rates_come_from_deltas() {
        let r = rig("rates", 0);
        status(&r, "connected", 1000, 5000, "", NOW);
        let first = r.bridge.read_at(NOW).stats;
        assert_eq!((first.tx_bytes, first.rx_bytes, first.tx_bytes_per_sec), (1000, 5000, 0));
        status(&r, "connected", 3000, 25000, "", NOW + 2000);
        let second = r.bridge.read_at(NOW + 2000).stats;
        assert_eq!((second.tx_bytes_per_sec, second.rx_bytes_per_sec), (1000, 10000));
    }

    #[test]
    fn start_writes_an_owner_only_config_and_starts_the_users_unit() {
        let r = rig("start", 0);
        r.bridge.start(&config()).unwrap();
        let written: Value = serde_json::from_str(&std::fs::read_to_string(r.dir.join("phone.conf")).unwrap()).unwrap();
        assert_eq!(written["address"], "10.10.10.2/24");
        assert_eq!(written["privateKey"], "cHJpdmF0ZQ==");
        assert_eq!(written["presharedKey"], "");
        assert!(r.dir.join("enabled").exists());
        let commands = r.commands.lock().unwrap();
        assert_eq!(commands.first().unwrap(), &["chmod", "600", &r.dir.join("phone.conf").to_string_lossy()]);
        assert_eq!(commands.last().unwrap(), &["systemctl", "restart", "cellbridge-linux@phone.service"]);
    }

    #[test]
    fn stop_clears_the_autostart_mark_and_stops_the_unit() {
        let r = rig("stop", 0);
        std::fs::write(r.dir.join("enabled"), "").unwrap();
        r.bridge.stop().unwrap();
        assert!(!r.dir.join("enabled").exists());
        assert_eq!(r.commands.lock().unwrap().last().unwrap(), &["systemctl", "stop", "cellbridge-linux@phone.service"]);
    }

    #[test]
    fn a_refused_systemctl_is_an_error_naming_the_reason() {
        let r = rig("refused", 1);
        assert_eq!(r.bridge.stop().unwrap_err(), "systemctl stop cellbridge-linux@phone.service failed: denied");
    }

    #[test]
    fn the_gateway_is_the_wifi_default_routes() {
        let routes = "default via 192.168.8.1 dev wlan0 proto dhcp metric 600\ndefault dev clat scope link metric 12000\n";
        assert_eq!(wifi_gateway(routes), Some("192.168.8.1".into()));
    }

    #[test]
    fn no_default_route_through_a_gateway_gives_none() {
        assert_eq!(wifi_gateway("default dev clat scope link metric 12000\n"), None);
        assert_eq!(wifi_gateway(""), None);
        assert_eq!(wifi_gateway("default via fe80::1 dev wlan0\n"), None);
    }

    #[test]
    fn the_identity_and_host_pins_are_kept_and_the_file_is_owner_only() {
        let r = rig("pins", 0);
        let files = SetupFiles::new(&r.dir, Box::new(Fake { commands: r.commands.clone(), code: 0 }));
        assert_eq!(files.identity(), None);
        files.save_identity("key").unwrap();
        files.save_host_pin("192.168.8.1:22", "SHA256:abc").unwrap();
        assert_eq!(files.identity().as_deref(), Some("key"));
        assert_eq!(files.host_pin("192.168.8.1:22").as_deref(), Some("SHA256:abc"));
        assert_eq!(files.host_pin("192.168.8.1:2222"), None);
        assert!(r.commands.lock().unwrap().iter().any(|c| c[0] == "chmod" && c[1] == "600" && c[2].ends_with("router-setup.json")));
    }
}
