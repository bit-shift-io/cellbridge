//! The `flutter_rust_bridge` surface.
//!
//! Everything here is a thin delegate: the bridge loop lives in
//! [`crate::bridge`] and the data path in the core modules. Keeping this file to
//! signatures keeps the generated Dart bindings small and readable.

use flutter_rust_bridge::frb;

use crate::bridge;
use crate::config::BridgeConfig;
use crate::stats::{BridgeStatus, Stats};

pub use crate::keys::BridgeKeypair;

/// Round-trip smoke test: the Rust core replies `"pong"`.
pub fn ping() -> String {
    "pong".to_string()
}

/// Start the Wi-Fi bridge.
///
/// `wg_socket_fd` is the WireGuard UDP socket prepared by Android and bound to
/// the Wi-Fi network. **Ownership transfers to Rust**: the caller must detach
/// the descriptor (`ParcelFileDescriptor.detachFd()`) and must not close it.
/// Pass `None` to let Rust bind an ordinary UDP socket, which is how the bridge
/// runs on a Linux desktop for development.
///
/// Returns an error if the bridge is already running, the configuration is
/// invalid, or the socket cannot be bound/adopted.
#[frb]
pub async fn start_bridge(cfg: BridgeConfig, wg_socket_fd: Option<i32>) -> Result<(), String> {
    bridge::start(cfg, wg_socket_fd).await
}

/// Stop the bridge and return it to [`crate::BridgeState::Idle`].
///
/// Safe to call when the bridge is not running.
pub async fn stop_bridge() -> Result<(), String> {
    bridge::stop().await
}

/// The current lifecycle state and last error, if any.
#[frb(sync)]
pub fn status() -> BridgeStatus {
    bridge::status()
}

/// The current byte, flow and rate counters.
#[frb(sync)]
pub fn stats() -> Stats {
    bridge::stats()
}

/// Generate a WireGuard key pair using the operating system's CSPRNG.
///
/// Both keys are standard WireGuard base64 (32 bytes, 44 characters). The
/// private key is clamped, matching `wg genkey`.
pub fn generate_keypair() -> BridgeKeypair {
    crate::keys::generate()
}

/// Derive the base64 public key for a base64 private key.
///
/// Input is clamped exactly as X25519 specifies, so a pasted `wg genkey`
/// private key yields the same public key `wg pubkey` reports. Malformed
/// base64 or a key that is not 32 bytes returns an error; the message never
/// includes the key material.
pub fn derive_public_key(private_key: String) -> Result<String, String> {
    crate::keys::derive_public(&private_key)
}

/// Starts router setup over SSH where this process opens its own connection
/// to the router (Linux; Android hands over a Wi-Fi-bound socket through JNI
/// instead). `request_json` is the setup request without the address:
/// username, password, priority, phonePublicKey, expectedFingerprint, phoneChoice.
pub fn start_router_setup(host: String, port: u16, request_json: String) -> Result<(), String> {
    use std::net::ToSocketAddrs;
    if host.is_empty() || host.len() > 253 || host.contains(char::is_whitespace) || port == 0 {
        return Err("Invalid router address".into());
    }
    let address = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|_| "Could not resolve the router address")?
        .find(|a| a.is_ipv4())
        .ok_or("No IPv4 router address")?;
    let socket = std::net::TcpStream::connect_timeout(&address, std::time::Duration::from_secs(15))
        .map_err(|_| "SSH connection failed. Check Wi-Fi, router address and port, then retry.")?;
    let request = serde_json::from_str(&request_json).map_err(|_| "Invalid router setup input")?;
    crate::provisioning::start(crate::native::runtime()?, socket, request)
}

/// The router address to prefill. `gateway` is the platform's best guess at the
/// Wi-Fi gateway; an unusable one (none, `0.0.0.0`, not IPv4) yields the usual
/// router default.
pub fn router_default_address(gateway: Option<String>) -> String {
    crate::provisioning::default_router_address(gateway)
}

/// The most mobile data (in MB, rounded up) router setup may use when it has to
/// download the router's packages through this device. The setup screen shows it.
pub fn router_setup_data_use_mb() -> u32 {
    crate::provisioning::PROXY_DATA_USE_MB
}

/// Plain-words headline, fix and optional action for a bridge error, with the
/// original text as detail. Unknown or missing text still gets a usable answer.
pub fn explain_bridge_error(raw: Option<String>) -> crate::error_help::ErrorHelp {
    crate::error_help::explain(raw.as_deref())
}

/// The router setup job's progress, as JSON.
pub fn router_setup_snapshot() -> String {
    crate::provisioning::snapshot_json()
}

/// Cancels router setup and clears what it returned.
pub fn cancel_router_setup() {
    crate::provisioning::cancel()
}
