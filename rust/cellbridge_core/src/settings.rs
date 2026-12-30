//! Saved settings: the bridge configuration and the home Wi-Fi names.
//!
//! The record's keys (`privateKey`, `address`, `peerPublicKey`, `presharedKey`,
//! `endpoint`, `mtu`, `homeWifiPatterns`) are the ones earlier versions of the
//! app wrote, so existing saved settings keep loading.

use crate::config::BridgeConfig;
use serde_json::{Map, Value};
use std::path::PathBuf;

/// One stored record: a flat JSON object.
pub type Record = Map<String, Value>;

pub const MIN_MTU: u32 = 1280;
pub const MAX_MTU: u32 = 1500;
/// What the home Wi-Fi names are before anyone changes them.
pub const DEFAULT_HOME_WIFI: &str = "spud*";

/// Where a record is kept. The desktop uses a file; Android keeps its own.
pub trait SettingsBackend {
    fn read(&self) -> Result<Option<Record>, String>;
    fn write(&self, record: Record) -> Result<(), String>;
}

/// `settings.json` in a directory, readable only by its owner.
pub struct FileBackend { path: PathBuf }

impl FileBackend {
    pub fn new(dir: PathBuf) -> Self { Self { path: dir.join("settings.json") } }
}

impl SettingsBackend for FileBackend {
    fn read(&self) -> Result<Option<Record>, String> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err("could not read the settings file".into()),
        };
        if text.trim().is_empty() { return Ok(None); }
        // Never echo the text: it may hold the private key.
        match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(map)) => Ok(Some(map)),
            Ok(_) => Err("settings file is not a JSON object".into()),
            Err(_) => Err("settings file is not valid JSON".into()),
        }
    }

    fn write(&self, record: Record) -> Result<(), String> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|_| "could not create the settings folder")?;
        }
        let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600)
            .open(&self.path).map_err(|_| "could not write the settings file")?;
        file.write_all(Value::Object(record).to_string().as_bytes()).map_err(|_| "could not write the settings file")?;
        file.sync_all().map_err(|_| "could not write the settings file")?;
        // `mode` above only applies to a new file; tighten an existing one too.
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(0o600)).map_err(|_| "could not protect the settings file")?;
        Ok(())
    }
}

pub struct SettingsStore<B: SettingsBackend> { backend: B }

impl<B: SettingsBackend> SettingsStore<B> {
    pub fn new(backend: B) -> Self { Self { backend } }

    /// The saved configuration, or `None` when nothing is stored.
    pub fn load(&self) -> Result<Option<BridgeConfig>, String> {
        match self.backend.read()? {
            Some(record) if record.contains_key("privateKey") => decode(&record).map(Some),
            _ => Ok(None),
        }
    }

    /// Validates and saves `config`, keeping the home Wi-Fi names.
    pub fn save(&self, config: &BridgeConfig) -> Result<(), String> {
        if let Some(error) = first_error(config) { return Err(error); }
        let previous = self.backend.read()?;
        let mut record = encode(config);
        if let Some(patterns) = previous.as_ref().and_then(|p| p.get("homeWifiPatterns")) {
            record.insert("homeWifiPatterns".into(), patterns.clone());
        }
        self.backend.write(record)
    }

    pub fn home_wifi(&self) -> Result<String, String> {
        Ok(self.backend.read()?
            .and_then(|r| r.get("homeWifiPatterns").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_else(|| DEFAULT_HOME_WIFI.into()))
    }

    /// Saves the names, keeping the configuration.
    pub fn save_home_wifi(&self, patterns: &str) -> Result<(), String> {
        let mut record = self.backend.read()?.unwrap_or_default();
        record.insert("homeWifiPatterns".into(), Value::String(patterns.into()));
        self.backend.write(record)
    }
}

/// The record for `config`. An unset preshared key is left out.
pub fn encode(config: &BridgeConfig) -> Record {
    let mut record = Record::new();
    record.insert("privateKey".into(), config.private_key.clone().into());
    record.insert("address".into(), config.address.clone().into());
    record.insert("peerPublicKey".into(), config.peer_public_key.clone().into());
    if let Some(key) = &config.preshared_key { record.insert("presharedKey".into(), key.clone().into()); }
    record.insert("endpoint".into(), config.endpoint.clone().into());
    record.insert("mtu".into(), config.mtu.into());
    record
}

/// Rebuilds a configuration from a record; the message never holds field values.
pub fn decode(record: &Record) -> Result<BridgeConfig, String> {
    let string = |key: &str| record.get(key).and_then(Value::as_str).map(str::to_string)
        .ok_or_else(|| format!("settings record is missing \"{key}\""));
    let mtu = record.get("mtu").and_then(Value::as_u64).and_then(|m| u16::try_from(m).ok())
        .ok_or("settings record is missing \"mtu\"")?;
    Ok(BridgeConfig {
        private_key: string("privateKey")?,
        address: string("address")?,
        peer_public_key: string("peerPublicKey")?,
        preshared_key: record.get("presharedKey").and_then(Value::as_str).filter(|k| !k.is_empty()).map(str::to_string),
        endpoint: string("endpoint")?,
        mtu,
    })
}

/// The first problem in field order, or `None` when `config` is valid.
pub fn first_error(config: &BridgeConfig) -> Option<String> {
    validate_private_key(&config.private_key)
        .or_else(|| validate_address(&config.address))
        .or_else(|| validate_peer_public_key(&config.peer_public_key))
        .or_else(|| validate_preshared_key(config.preshared_key.as_deref().unwrap_or("")))
        .or_else(|| validate_endpoint(&config.endpoint))
        .or_else(|| validate_mtu_number(u32::from(config.mtu)))
}

pub fn validate_private_key(value: &str) -> Option<String> { required_key(value, "Private key") }
pub fn validate_peer_public_key(value: &str) -> Option<String> { required_key(value, "Peer public key") }

/// A blank preshared key means "not used".
pub fn validate_preshared_key(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || is_wireguard_key(value) { None }
    else { Some("Preshared key must be a base64-encoded 32-byte key.".into()) }
}

pub fn validate_address(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() { return Some("Address is required.".into()); }
    if !is_cidr(value) { return Some("Address must be in CIDR form, e.g. 10.7.0.2/24.".into()); }
    None
}

pub fn validate_endpoint(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() { return Some("Endpoint is required.".into()); }
    if !is_host_port(value) { return Some("Endpoint must be in host:port form.".into()); }
    None
}

/// The MTU as typed in a form.
pub fn validate_mtu(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() { return Some("MTU is required.".into()); }
    match value.parse::<u32>() {
        Ok(n) => validate_mtu_number(n),
        Err(_) => Some(mtu_message()),
    }
}

pub fn validate_mtu_number(value: u32) -> Option<String> {
    if (MIN_MTU..=MAX_MTU).contains(&value) { None } else { Some(mtu_message()) }
}

fn mtu_message() -> String { format!("MTU must be a number between {MIN_MTU} and {MAX_MTU}.") }

fn required_key(value: &str, label: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() { Some(format!("{label} is required.")) }
    else if !is_wireguard_key(value) { Some(format!("{label} must be a base64-encoded 32-byte key.")) }
    else { None }
}

/// 32 bytes as 44 base64 characters: 43 of the alphabet and one `=`. A shape
/// check only; the WireGuard code decides whether a key is usable.
fn is_wireguard_key(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 44 && bytes[43] == b'='
        && bytes[..43].iter().all(|b| b.is_ascii_alphanumeric() || *b == b'+' || *b == b'/')
}

fn is_cidr(value: &str) -> bool {
    let Some((ip, prefix)) = value.split_once('/') else { return false };
    if prefix.contains('/') { return false; }
    let octets: Vec<&str> = ip.split('.').collect();
    octets.len() == 4
        && octets.iter().all(|o| !o.is_empty() && o.bytes().all(|b| b.is_ascii_digit()) && o.parse::<u32>().is_ok_and(|n| n <= 255))
        && !prefix.is_empty() && prefix.bytes().all(|b| b.is_ascii_digit()) && prefix.parse::<u32>().is_ok_and(|n| n <= 32)
}

/// `host:port`, with an IPv6 host in brackets; the port is 1-65535.
fn is_host_port(value: &str) -> bool {
    let port = if let Some(rest) = value.strip_prefix('[') {
        let Some((host, port)) = rest.split_once("]:") else { return false };
        if host.is_empty() || !host.bytes().all(|b| b.is_ascii_hexdigit() || b == b':') { return false; }
        port
    } else {
        let Some((host, port)) = value.rsplit_once(':') else { return false };
        if host.is_empty() || host.contains(char::is_whitespace) || host.contains(':') { return false; }
        port
    };
    !port.is_empty() && port.len() <= 5 && port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u32>().is_ok_and(|n| (1..=65535).contains(&n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
    const PEER: &str = "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB=";

    fn config() -> BridgeConfig {
        BridgeConfig { private_key: KEY.into(), address: "10.7.0.2/24".into(), peer_public_key: PEER.into(),
            preshared_key: None, endpoint: "203.0.113.1:51820".into(), mtu: 1420 }
    }

    #[derive(Default)]
    struct Memory { record: RefCell<Option<Record>>, writes: RefCell<usize> }
    impl SettingsBackend for &Memory {
        fn read(&self) -> Result<Option<Record>, String> { Ok(self.record.borrow().clone()) }
        fn write(&self, record: Record) -> Result<(), String> { *self.record.borrow_mut() = Some(record); *self.writes.borrow_mut() += 1; Ok(()) }
    }

    #[test]
    fn keys_must_be_44_character_base64_with_one_pad() {
        assert_eq!(validate_private_key(""), Some("Private key is required.".into()));
        assert_eq!(validate_private_key("short"), Some("Private key must be a base64-encoded 32-byte key.".into()));
        assert_eq!(validate_peer_public_key("   "), Some("Peer public key is required.".into()));
        assert_eq!(validate_private_key(KEY), None);
        assert_eq!(validate_private_key(&format!(" {KEY} ")), None, "trimmed");
        assert!(validate_private_key(&KEY.replace("A", "!")).is_some());
    }

    #[test]
    fn a_blank_preshared_key_means_not_used() {
        assert_eq!(validate_preshared_key(""), None);
        assert_eq!(validate_preshared_key("  "), None);
        assert_eq!(validate_preshared_key(KEY), None);
        assert_eq!(validate_preshared_key("nope"), Some("Preshared key must be a base64-encoded 32-byte key.".into()));
    }

    #[test]
    fn addresses_are_ipv4_cidr() {
        assert_eq!(validate_address(""), Some("Address is required.".into()));
        for bad in ["10.7.0.2", "10.7.0.2/33", "10.7.0/24", "300.7.0.2/24", "10.7.0.2/", "a.b.c.d/24", "10.7.0.2/24/1"] {
            assert_eq!(validate_address(bad), Some("Address must be in CIDR form, e.g. 10.7.0.2/24.".into()), "{bad}");
        }
        assert_eq!(validate_address("10.7.0.2/24"), None);
        assert_eq!(validate_address("0.0.0.0/0"), None);
    }

    #[test]
    fn endpoints_are_host_port_with_a_valid_port() {
        assert_eq!(validate_endpoint(""), Some("Endpoint is required.".into()));
        for bad in ["host", "host:0", "host:65536", "host:abc", ":51820", "a b:80", "[::1]", "[::1]:", "host:80:80"] {
            assert_eq!(validate_endpoint(bad), Some("Endpoint must be in host:port form.".into()), "{bad}");
        }
        for good in ["203.0.113.1:51820", "example.com:1", "[2001:db8::1]:51820", "host:65535"] {
            assert_eq!(validate_endpoint(good), None, "{good}");
        }
    }

    #[test]
    fn mtu_is_a_number_in_range() {
        assert_eq!(validate_mtu(""), Some("MTU is required.".into()));
        let message = Some("MTU must be a number between 1280 and 1500.".to_string());
        assert_eq!(validate_mtu("abc"), message);
        assert_eq!(validate_mtu("1279"), message);
        assert_eq!(validate_mtu("1501"), message);
        assert_eq!(validate_mtu("1280"), None);
        assert_eq!(validate_mtu(" 1500 "), None);
        assert_eq!(validate_mtu_number(1420), None);
    }

    #[test]
    fn the_first_error_follows_field_order() {
        let mut c = config();
        assert_eq!(first_error(&c), None);
        c.mtu = 10;
        c.address = "x".into();
        assert!(first_error(&c).unwrap().starts_with("Address"));
    }

    #[test]
    fn saving_an_invalid_config_writes_nothing() {
        let memory = Memory::default();
        let store = SettingsStore::new(&memory);
        let mut c = config();
        c.endpoint = "bad".into();
        assert_eq!(store.save(&c), Err("Endpoint must be in host:port form.".into()));
        assert_eq!(*memory.writes.borrow(), 0);
    }

    #[test]
    fn a_config_round_trips_and_an_unset_preshared_key_is_omitted() {
        let memory = Memory::default();
        let store = SettingsStore::new(&memory);
        assert!(store.load().unwrap().is_none());
        store.save(&config()).unwrap();
        assert!(!memory.record.borrow().as_ref().unwrap().contains_key("presharedKey"));
        assert!(store.load().unwrap().unwrap() == config());
        let mut with = config();
        with.preshared_key = Some(KEY.into());
        store.save(&with).unwrap();
        assert_eq!(store.load().unwrap().unwrap().preshared_key.as_deref(), Some(KEY));
    }

    #[test]
    fn home_wifi_defaults_only_when_absent_and_an_empty_value_is_kept() {
        let memory = Memory::default();
        let store = SettingsStore::new(&memory);
        assert_eq!(store.home_wifi().unwrap(), "spud*");
        store.save_home_wifi("").unwrap();
        assert_eq!(store.home_wifi().unwrap(), "");
        assert!(store.load().unwrap().is_none(), "names alone are not a configuration");
    }

    #[test]
    fn saving_the_config_keeps_the_names_and_saving_the_names_keeps_the_config() {
        let memory = Memory::default();
        let store = SettingsStore::new(&memory);
        store.save_home_wifi("spud*, cabin").unwrap();
        store.save(&config()).unwrap();
        assert_eq!(store.home_wifi().unwrap(), "spud*, cabin");
        store.save_home_wifi("cabin").unwrap();
        assert!(store.load().unwrap().unwrap() == config());
    }

    #[test]
    fn a_record_missing_a_field_is_refused_without_quoting_values() {
        let mut record = encode(&config());
        record.remove("mtu");
        assert_eq!(decode(&record).err().unwrap(), "settings record is missing \"mtu\"");
        let mut record = encode(&config());
        record.remove("endpoint");
        let error = decode(&record).err().unwrap();
        assert!(!error.contains(KEY));
    }

    #[test]
    fn reads_a_settings_file_written_by_the_earlier_app_and_writes_the_same_keys() {
        let dir = std::env::temp_dir().join(format!("cb-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/earlier_app_settings.json"), dir.join("settings.json")).unwrap();
        let store = SettingsStore::new(FileBackend::new(dir.clone()));
        let loaded = store.load().unwrap().unwrap();
        assert_eq!(loaded.endpoint, "203.0.113.1:51820");
        assert_eq!(loaded.mtu, 1420);
        assert!(loaded.preshared_key.is_some());
        assert_eq!(store.home_wifi().unwrap(), "spud*, cabin");
        store.save(&loaded).unwrap();
        let written: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap();
        let mut keys: Vec<_> = written.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, ["address", "endpoint", "homeWifiPatterns", "mtu", "peerPublicKey", "presharedKey", "privateKey"]);
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(dir.join("settings.json")).unwrap().permissions().mode() & 0o777, 0o600);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_broken_file_is_reported_without_its_contents() {
        let dir = std::env::temp_dir().join(format!("cb-broken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), format!("{{\"privateKey\":\"{KEY}\" oops")).unwrap();
        let error = FileBackend::new(dir.clone()).read().err().unwrap();
        assert_eq!(error, "settings file is not valid JSON");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
