//! The text a router prints and shows as a QR: `CELLBRIDGE1:{json}`. Parsed here
//! so every shell (paste, scan, the router-setup flow) agrees on what is valid.

use crate::config::BridgeConfig;
use crate::settings::*;
use serde_json::Value;

/// Identifies a CellBridge setup payload.
pub const SETUP_PREFIX: &str = "CELLBRIDGE1:";

const INVALID: &str = "not a CellBridge setup QR code";

/// Router settings and, when the router generated one, the phone's key pair.
pub struct SetupPayload {
    pub address: String,
    pub peer_public_key: String,
    pub preshared_key: Option<String>,
    pub endpoint: String,
    pub mtu: u16,
    pub phone_public_key: Option<String>,
    pub phone_private_key: Option<String>,
}

/// Parses setup text. Every failure is the same generic message; the text is
/// never echoed, because it may hold a private key.
pub fn parse(raw: &str) -> Result<SetupPayload, String> {
    let text = raw.trim().strip_prefix(SETUP_PREFIX).ok_or(INVALID)?;
    let Value::Object(map) = serde_json::from_str::<Value>(text).map_err(|_| INVALID)? else { return Err(INVALID.into()) };

    let required = |key: &str| match map.get(key) {
        Some(Value::String(s)) if !s.is_empty() => Ok(s.clone()),
        _ => Err(INVALID.to_string()),
    };
    let optional = |key: &str| -> Result<Option<String>, String> {
        match map.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok((!s.is_empty()).then(|| s.clone())),
            Some(_) => Err(INVALID.to_string()),
        }
    };

    let address = required("address")?;
    let peer_public_key = required("peerPublicKey")?;
    let endpoint = required("endpoint")?;
    let mtu = map.get("mtu").and_then(Value::as_i64).ok_or(INVALID)?;
    let preshared_key = optional("presharedKey")?;
    let phone_public_key = optional("phonePublicKey")?;
    // A supplied private key that is empty or the wrong type is a broken
    // payload, not permission to keep using an unrelated phone key.
    let phone_private_key = if map.contains_key("phonePrivateKey") { Some(required("phonePrivateKey")?.trim().to_string()) } else { None };

    let mtu_ok = u32::try_from(mtu).ok().is_some_and(|m| validate_mtu_number(m).is_none());
    let invalid = validate_address(&address).is_some()
        || validate_peer_public_key(&peer_public_key).is_some()
        || validate_preshared_key(preshared_key.as_deref().unwrap_or("")).is_some()
        || validate_endpoint(&endpoint).is_some()
        || !mtu_ok
        || phone_private_key.as_ref().is_some_and(|k| validate_private_key(k).is_some() || phone_public_key.is_none())
        || phone_public_key.as_ref().is_some_and(|k| validate_peer_public_key(k).is_some());
    if invalid { return Err(INVALID.into()); }

    Ok(SetupPayload { address, peer_public_key, preshared_key, endpoint, mtu: mtu as u16, phone_public_key, phone_private_key })
}

/// The configuration for this payload using `private_key` as the phone's key.
pub fn to_config(payload: &SetupPayload, private_key: &str) -> BridgeConfig {
    BridgeConfig {
        private_key: private_key.into(),
        address: payload.address.clone(),
        peer_public_key: payload.peer_public_key.clone(),
        preshared_key: payload.preshared_key.clone(),
        endpoint: payload.endpoint.clone(),
        mtu: payload.mtu,
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PEER: &str = "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB=";
    const PSK: &str = "CCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC=";
    const PHONE_PUB: &str = "DDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDD=";
    const PHONE_PRIV: &str = "dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo=";

    fn base() -> Value {
        json!({"address":"10.10.10.2/24","peerPublicKey":PEER,"presharedKey":PSK,
               "endpoint":"192.168.8.1:51820","mtu":1420,"phonePublicKey":PHONE_PUB})
    }
    fn encode(v: &Value) -> String { format!("{SETUP_PREFIX}{v}") }
    fn with(key: &str, value: Value) -> Value { let mut v = base(); v[key] = value; v }
    fn without(key: &str) -> Value { let mut v = base(); v.as_object_mut().unwrap().remove(key); v }

    #[test]
    fn parses_a_complete_payload() {
        let p = parse(&encode(&base())).unwrap();
        assert_eq!((p.address.as_str(), p.endpoint.as_str(), p.mtu), ("10.10.10.2/24", "192.168.8.1:51820", 1420));
        assert_eq!(p.peer_public_key, PEER);
        assert_eq!(p.preshared_key.as_deref(), Some(PSK));
        assert_eq!(p.phone_public_key.as_deref(), Some(PHONE_PUB));
    }

    #[test]
    fn an_absent_or_empty_preshared_key_is_none() {
        assert!(parse(&encode(&without("presharedKey"))).unwrap().preshared_key.is_none());
        assert!(parse(&encode(&with("presharedKey", json!("")))).unwrap().preshared_key.is_none());
    }

    #[test]
    fn an_absent_phone_public_key_is_none() {
        assert!(parse(&encode(&without("phonePublicKey"))).unwrap().phone_public_key.is_none());
    }

    #[test]
    fn a_generated_phone_private_key_is_kept_and_legacy_payloads_have_none() {
        let p = parse(&encode(&with("phonePrivateKey", json!(PHONE_PRIV)))).unwrap();
        assert_eq!(p.phone_private_key.as_deref(), Some(PHONE_PRIV));
        assert!(parse(&encode(&base())).unwrap().phone_private_key.is_none());
    }

    #[test]
    fn a_provided_invalid_phone_private_key_is_refused_without_exposing_it() {
        for value in [Value::Null, json!(""), json!(42), json!("SECRET_PRIVATE_KEY")] {
            let error = parse(&encode(&with("phonePrivateKey", value))).err().expect("refused");
            assert!(!error.contains("SECRET_PRIVATE_KEY"));
        }
    }

    #[test]
    fn a_phone_private_key_needs_its_public_key() {
        let mut v = with("phonePrivateKey", json!(PHONE_PRIV));
        v.as_object_mut().unwrap().remove("phonePublicKey");
        assert!(parse(&encode(&v)).is_err());
    }

    #[test]
    fn surrounding_whitespace_is_trimmed() {
        assert_eq!(parse(&format!("  {}\n", encode(&base()))).unwrap().address, "10.10.10.2/24");
    }

    #[test]
    fn a_foreign_prefix_malformed_json_and_non_objects_are_refused() {
        assert!(parse("OTHER:{}").is_err());
        assert!(parse(&format!("{SETUP_PREFIX}{{")).is_err());
        assert!(parse(&format!("{SETUP_PREFIX}[1]")).is_err());
    }

    #[test]
    fn missing_required_fields_are_refused() {
        for key in ["address", "peerPublicKey", "endpoint", "mtu"] {
            assert!(parse(&encode(&without(key))).is_err(), "{key}");
        }
    }

    #[test]
    fn wrong_field_types_are_refused() {
        assert!(parse(&encode(&with("mtu", json!("1420")))).is_err());
    }

    #[test]
    fn invalid_field_values_are_refused() {
        for (key, value) in [("address", json!("not-a-cidr")), ("peerPublicKey", json!("not-a-key")),
            ("presharedKey", json!("not-a-key")), ("endpoint", json!("not-a-host-port")),
            ("mtu", json!(99999)), ("mtu", json!(-1)), ("phonePublicKey", json!("not-a-key"))] {
            assert!(parse(&encode(&with(key, value))).is_err(), "{key}");
        }
    }

    #[test]
    fn errors_never_echo_the_payload() {
        let error = parse(&format!("{SETUP_PREFIX}{{\"address\":\"SECRET_MARKER\"}}")).err().unwrap();
        assert!(!error.contains("SECRET_MARKER"));
    }

    #[test]
    fn the_config_uses_the_given_phone_key() {
        let c = to_config(&parse(&encode(&base())).unwrap(), PHONE_PRIV);
        assert_eq!(c.private_key, PHONE_PRIV);
        assert_eq!(c.endpoint, "192.168.8.1:51820");
    }
}
