//! Router setup lives in the Rust core; the app only renders its snapshot.

use base64::{Engine, engine::general_purpose::STANDARD};
use russh::{ChannelMsg, client};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, net::{Shutdown, TcpStream}, sync::{Arc, Mutex, OnceLock}, time::Duration};
use crate::package_proxy::{FetchError, Fetcher, HttpsFetcher, PackageProxy};
use tokio::{runtime::Runtime, sync::oneshot, time::timeout};

/// Session-only input. Never derive Debug or place this in diagnostics/storage.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub username: String,
    pub password: String,
    /// Register mode: the new phone's priority. Unused when managing phones.
    #[serde(default)]
    pub priority: u8,
    #[serde(default)]
    pub phone_public_key: String,
    /// This device's name, shown in the router's phone list. Optional.
    #[serde(default)]
    pub phone_name: Option<String>,
    pub expected_fingerprint: Option<String>,
    #[serde(default)]
    pub mode: Mode,
    /// Phones mode only: one change to make before listing.
    #[serde(default)]
    pub edit: Option<Edit>,
    /// `new` adds this phone; `wgN` replaces that phone. Unset until the user
    /// has been shown the router's phones.
    pub phone_choice: Option<String>,
}

/// What a job does once logged in.
#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Register this phone (the setup flow).
    #[default]
    Register,
    /// List the router's phones, optionally after one change.
    Phones,
}

/// A change the Phones screen can make.
#[derive(Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Edit {
    Update { interface: String, priority: u8, name: String },
    Repair { interface: String },
    /// Every registered phone, once, in the new order: first is used first.
    Reorder { order: Vec<String> },
}

/// What the Phones screen shows.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhonesView {
    pub phones: Vec<PhoneEntry>,
    /// Slots an interrupted setup left half-made; each can be repaired.
    pub stale: Vec<String>,
}

/// One thing the user can pick when the router already has phones: add this
/// phone (`choice == "new"`) or replace the phone in a slot (`wgN`).
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneOption {
    pub choice: String,
    pub label: String,
    /// The existing phone's priority; none for adding a new phone.
    pub priority: Option<u32>,
    pub handshake_age_seconds: Option<u64>,
    /// A priority (1-10) the app can offer that no other phone holds.
    pub suggested_priority: u8,
    /// The priorities this choice can take: those no other phone holds.
    pub priorities: Vec<u8>,
    pub enabled: bool,
    /// An unfinished slot: choosing it repairs the slot, then adds this phone.
    pub stale: bool,
}

/// What the skin renders at `choosePhone`. The core made every decision in it.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneChoice {
    pub options: Vec<PhoneOption>,
    pub default_choice: String,
    /// The router holds the maximum number of phones, so only Replace is possible.
    pub full: bool,
    /// How many phones a router can hold.
    pub limit: usize,
}

const PHONE_LIMIT: usize = 8;
const FALLBACK_ROUTER_ADDRESS: &str = "192.168.1.1";

/// One phone already registered on the router. Carries no key material.
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PhoneEntry {
    pub interface: String,
    pub priority: u32,
    pub label: String,
    pub handshake_age_seconds: Option<u64>,
    /// This is the phone being set up: it is already registered.
    pub current: bool,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RouterSettings {
    pub address: String,
    pub peer_public_key: String,
    pub preshared_key: String,
    pub endpoint: String,
    pub mtu: u16,
    pub phone_public_key: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub state: String,
    pub logs: VecDeque<String>,
    pub fingerprint: Option<String>,
    pub error: Option<String>,
    pub result: Option<RouterSettings>,
    /// Set while paused at `choosePhone`.
    pub phone_options: Option<PhoneChoice>,
    /// Set at `phones`.
    pub phones: Option<PhonesView>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self { state: "idle".into(), logs: VecDeque::new(), fingerprint: None, error: None, result: None, phone_options: None, phones: None }
    }
}

type Progress = Arc<Mutex<Snapshot>>;
struct Job { progress: Progress, cancel: Option<oneshot::Sender<()>>, choice: Option<String> }

fn job() -> &'static Mutex<Job> {
    static JOB: OnceLock<Mutex<Job>> = OnceLock::new();
    JOB.get_or_init(|| Mutex::new(Job { progress: Arc::new(Mutex::new(Snapshot::default())), cancel: None, choice: None }))
}

fn forget_choice() {
    job().lock().unwrap_or_else(|e| e.into_inner()).choice = None;
}

pub fn snapshot_json() -> String {
    let job = job().lock().unwrap_or_else(|e| e.into_inner());
    let snapshot = job.progress.lock().unwrap_or_else(|e| e.into_inner());
    serde_json::to_string(&*snapshot).unwrap_or_else(|_| "{\"state\":\"error\"}".into())
}

pub fn cancel() {
    let mut job = job().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(cancel) = job.cancel.take() { let _ = cancel.send(()); }
    job.choice = None;
    // Clear returned credentials as well as the SSH task on navigation away.
    *job.progress.lock().unwrap_or_else(|e| e.into_inner()) = Snapshot::default();
}

/// Starts a job on the headless runtime. The connected Wi-Fi stream is owned
/// from entry, including validation failures and cancellation.
pub fn start(rt: &Runtime, socket: TcpStream, mut request: Request) -> Result<(), String> {
    let registering = request.mode == Mode::Register;
    if (registering && (!(1..=10).contains(&request.priority) || !valid_key(&request.phone_public_key))) ||
        request.phone_name.as_deref().is_some_and(|n| !valid_name(n)) ||
        request.username.is_empty() || request.username.len() > 128 || request.password.len() > 4096 ||
        request.phone_choice.as_deref().is_some_and(|choice| !valid_choice(choice)) {
        return Err("Invalid router setup input".into());
    }
    socket.set_nonblocking(true).map_err(|_| "Could not prepare Wi-Fi TCP socket")?;
    let shutdown = socket.try_clone().map_err(|_| "Could not own Wi-Fi TCP socket")?;
    let mut job = job().lock().unwrap_or_else(|e| e.into_inner());
    if matches!(job.progress.lock().unwrap_or_else(|e| e.into_inner()).state.as_str(),
        "connecting" | "uploading" | "checkingInternet" | "listingPhones" | "registering" | "updating") {
        return Err("Router setup is already running".into());
    }
    if let Some(cancel) = job.cancel.take() { let _ = cancel.send(()); }
    request.phone_choice = remember_choice(&mut job.choice, request.phone_choice.take());
    let progress = Arc::new(Mutex::new(Snapshot { state: "connecting".into(), ..Snapshot::default() }));
    let (cancel_tx, cancel_rx) = oneshot::channel();
    job.progress = progress.clone();
    job.cancel = Some(cancel_tx);
    rt.spawn(async move {
        // Shutdown the underlying socket even if russh still owns an internal
        // session task when this future is cancelled/times out.
        struct ShutdownSocket(TcpStream);
        impl Drop for ShutdownSocket { fn drop(&mut self) { let _ = self.0.shutdown(Shutdown::Both); } }
        let _shutdown = ShutdownSocket(shutdown);
        let result = tokio::select! {
            result = timeout(Duration::from_secs(900), run(socket, request, progress.clone(), Uplink::https())) =>
                result.unwrap_or_else(|_| Err("Router setup timed out; inspect the output and retry".into())),
            _ = cancel_rx => return,
        };
        if let Err(message) = result {
            // A failed attempt asks the router again instead of repeating a stale choice.
            forget_choice();
            let mut state = progress.lock().unwrap_or_else(|e| e.into_inner());
            state.error = Some(message.clone());
            state.state = "error".into();
            push_log(&mut state, message);
        }
    });
    Ok(())
}

fn push_log(snapshot: &mut Snapshot, message: String) {
    if snapshot.logs.len() == 400 { snapshot.logs.pop_front(); }
    snapshot.logs.push_back(message);
}

fn stage(progress: &Progress, state: &str, message: &str) {
    let mut snapshot = progress.lock().unwrap_or_else(|e| e.into_inner());
    snapshot.state = state.into();
    push_log(&mut snapshot, message.into());
}

/// The choice sent now wins and is kept; with none sent, the kept one is reused
/// so a retry after a pause repeats the user's decision.
fn remember_choice(stored: &mut Option<String>, requested: Option<String>) -> Option<String> {
    if requested.is_some() { *stored = requested; }
    stored.clone()
}

/// The router address to show first. `gateway` is what the platform found for
/// the Wi-Fi link; anything that is not a usable IPv4 address falls back to the
/// most common router address.
pub fn default_router_address(gateway: Option<String>) -> String {
    gateway.map(|g| g.trim().to_string())
        .filter(|g| g.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| !ip.is_unspecified()))
        .unwrap_or_else(|| FALLBACK_ROUTER_ADDRESS.into())
}

/// A priority the app can offer (1-10). Replacing keeps the old phone's when it
/// fits. A new phone goes to the end of the list, one after the last; if there is
/// no room there, the lowest one no other phone on the router holds.
fn suggested_priority(phones: &[PhoneEntry], replacing: Option<&PhoneEntry>) -> u8 {
    if let Some(phone) = replacing && (1..=10).contains(&phone.priority) { return phone.priority as u8; }
    if replacing.is_none() && let Some(next) = phones.iter().map(|p| p.priority).filter(|p| (1..=10).contains(p)).max()
        .map(|last| last + 1).filter(|next| *next <= 10) { return next as u8; }
    let taken: std::collections::HashSet<u32> = phones.iter()
        .filter(|p| replacing.is_none_or(|r| r.interface != p.interface)).map(|p| p.priority).collect();
    (1..=10u8).find(|value| !taken.contains(&u32::from(*value))).unwrap_or(10)
}

/// Priorities the skin may offer: one per phone slot, minus any another phone holds.
/// A replaced phone keeps the right to its own, even a legacy one above the slot count.
fn free_priorities(phones: &[PhoneEntry], replacing: Option<&PhoneEntry>) -> Vec<u8> {
    let taken: std::collections::HashSet<u32> = phones.iter()
        .filter(|p| replacing.is_none_or(|r| r.interface != p.interface)).map(|p| p.priority).collect();
    let mut offered: Vec<u8> = (1..=PHONE_LIMIT as u8).filter(|v| !taken.contains(&u32::from(*v))).collect();
    if let Some(own) = replacing.map(|r| r.priority).filter(|p| (1..=10).contains(p)) {
        if !offered.contains(&(own as u8)) { offered.push(own as u8); offered.sort_unstable(); }
    }
    offered
}

/// Builds everything the skin needs to offer Add or Replace.
fn phone_choice(phones: &[PhoneEntry], stale: &[String]) -> PhoneChoice {
    let full = phones.len() >= PHONE_LIMIT;
    let mut options = vec![PhoneOption {
        choice: "new".into(), label: String::new(), priority: None, handshake_age_seconds: None,
        suggested_priority: suggested_priority(phones, None), priorities: free_priorities(phones, None), enabled: !full, stale: false,
    }];
    options.extend(phones.iter().map(|p| PhoneOption {
        choice: p.interface.clone(), label: p.label.clone(), priority: Some(p.priority),
        handshake_age_seconds: p.handshake_age_seconds, suggested_priority: suggested_priority(phones, Some(p)), priorities: free_priorities(phones, Some(p)), enabled: true, stale: false,
    }));
    options.extend(stale.iter().map(|slot| PhoneOption {
        choice: format!("repair-{slot}"), label: String::new(), priority: None, handshake_age_seconds: None,
        suggested_priority: suggested_priority(phones, None), priorities: free_priorities(phones, None), enabled: !full, stale: true,
    }));
    let default_choice = if full { phones[0].interface.clone() } else { "new".into() };
    PhoneChoice { options, default_choice, full, limit: PHONE_LIMIT }
}

/// A phone choice is `new` or one phone slot, `wg0` through `wg7`.
fn valid_choice(value: &str) -> bool {
    value == "new" || is_phone_interface(value) || value.strip_prefix("repair-").is_some_and(is_phone_interface)
}

/// A phone name the router can store: letters, digits, dot, dash, underscore.
pub fn valid_name(value: &str) -> bool {
    !value.is_empty() && value.len() <= 64 && value.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
}

/// Turns a device name ("Pixel 8 Pro") into one the router accepts ("Pixel-8-Pro").
pub fn sanitize_name(raw: &str) -> Option<String> {
    let cleaned: String = raw.trim().chars().map(|c| if c.is_ascii_alphanumeric() || "_.-".contains(c) { c } else { '-' }).collect();
    let cleaned = cleaned.trim_matches('-').chars().take(64).collect::<String>();
    (!cleaned.is_empty()).then_some(cleaned)
}

fn is_phone_interface(value: &str) -> bool {
    value.len() == 3 && value.starts_with("wg") && matches!(value.as_bytes()[2], b'0'..=b'7')
}

#[cfg(test)]
fn parse_phones(stdout: &[u8]) -> Result<Vec<PhoneEntry>, String> { parse_listing(stdout).map(|(phones, _)| phones) }

fn parse_listing(stdout: &[u8]) -> Result<(Vec<PhoneEntry>, Vec<String>), String> {
    #[derive(Deserialize)]
    struct Listing { phones: Vec<PhoneEntry>, #[serde(default)] stale: Vec<String> }
    let invalid = || "Router returned an invalid phone list".to_string();
    let text = std::str::from_utf8(stdout).map_err(|_| invalid())?;
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let payload = lines.next().and_then(|l| l.strip_prefix("CELLBRIDGE-PHONES:")).ok_or_else(invalid)?;
    if lines.next().is_some() { return Err(invalid()); }
    let listing: Listing = serde_json::from_str(payload).map_err(|_| invalid())?;
    if listing.phones.len() > 8 || listing.phones.iter().any(|p| !is_phone_interface(&p.interface) || p.priority == 0 ||
        p.label.len() > 64 || !p.label.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))) {
        return Err(invalid());
    }
    if listing.stale.len() > 8 || listing.stale.iter().any(|s| !is_phone_interface(s)) { return Err(invalid()); }
    Ok((listing.phones, listing.stale))
}

fn valid_key(value: &str) -> bool {
    value.len() == 44 && STANDARD.decode(value).is_ok_and(|v| v.len() == 32)
}

fn parse_result(stdout: &[u8], expected_key: &str) -> Result<RouterSettings, String> {
    let invalid = || "Router returned invalid or mismatched phone settings".to_string();
    let text = std::str::from_utf8(stdout).map_err(|_| invalid())?;
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let payload = lines.next().and_then(|l| l.strip_prefix("CELLBRIDGE1:")).ok_or_else(invalid)?;
    if lines.next().is_some() { return Err(invalid()); }
    let result: RouterSettings = serde_json::from_str(payload).map_err(|_| invalid())?;
    let (address, prefix) = result.address.split_once('/').ok_or_else(invalid)?;
    let ip: std::net::Ipv4Addr = address.parse().map_err(|_| invalid())?;
    let octets = ip.octets();
    if result.phone_public_key != expected_key || !valid_key(&result.peer_public_key) ||
        !valid_key(&result.preshared_key) || prefix != "24" || octets[0..2] != [10, 10] ||
        !(10..=17).contains(&octets[2]) || octets[3] != 2 || !(576..=9000).contains(&result.mtu) ||
        result.endpoint.parse::<std::net::SocketAddr>().is_err() {
        return Err(invalid());
    }
    Ok(result)
}

#[derive(Default)]
struct LogDecoder { buffer: Vec<u8>, discarding: bool }

impl LogDecoder {
    fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut output = Vec::new();
        for &b in bytes {
            if b == b'\n' {
                if !self.discarding {
                    let text = String::from_utf8_lossy(&self.buffer);
                    let lower = text.to_ascii_lowercase();
                    if lower.contains("privatekey") || lower.contains("private_key") ||
                        lower.contains("presharedkey") || lower.contains("preshared_key") ||
                        text.contains("CELLBRIDGE1:") {
                        output.push("[key material omitted]".into());
                    } else {
                        // Keys are base64 encoded 32-byte values. Sanitize even
                        // unexpected tool output before it reaches UI/copy logs.
                        let mut clean = String::new();
                        let mut token = String::new();
                        for ch in text.chars().chain(std::iter::once('\n')) {
                            if ch.is_ascii_alphanumeric() || "+/=".contains(ch) { token.push(ch); }
                            else {
                                if valid_key(&token) { clean.push_str("[key omitted]"); }
                                else { clean.push_str(&token); }
                                token.clear();
                                if !ch.is_control() || ch == '\t' { clean.push(ch); }
                            }
                        }
                        if !clean.trim().is_empty() { output.push(clean); }
                    }
                } else { output.push("[oversized output line omitted]".into()); }
                self.buffer.clear();
                self.discarding = false;
            } else if !self.discarding {
                if self.buffer.len() == 8192 { self.buffer.clear(); self.discarding = true; }
                else { self.buffer.push(b); }
            }
        }
        output
    }
}

type BoxFuture<T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send>>;

/// This device's own internet, as the package proxy sees it. Closures so tests
/// need no network.
pub struct Uplink {
    fetch: Box<dyn Fn(String, usize) -> BoxFuture<Result<Vec<u8>, FetchError>> + Send + Sync>,
    reachable: Box<dyn Fn(String) -> BoxFuture<bool> + Send + Sync>,
}

impl Uplink {
    pub fn new(
        fetch: impl Fn(String, usize) -> BoxFuture<Result<Vec<u8>, FetchError>> + Send + Sync + 'static,
        reachable: impl Fn(String) -> BoxFuture<bool> + Send + Sync + 'static,
    ) -> Self { Self { fetch: Box::new(fetch), reachable: Box::new(reachable) } }

    /// The real thing: HTTPS with verified certificates over whichever network this process uses.
    pub fn https() -> Self {
        let fetcher = Arc::new(HttpsFetcher::new());
        Self::new(
            move |url, max| { let fetcher = fetcher.clone(); Box::pin(async move { fetcher.fetch(&url, max).await }) },
            |host| Box::pin(async move {
                matches!(timeout(Duration::from_secs(6), tokio::net::TcpStream::connect((host.as_str(), 443))).await, Ok(Ok(_)))
            }),
        )
    }
}

impl Fetcher for Uplink {
    async fn fetch(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, FetchError> { (self.fetch)(url.to_string(), max_bytes).await }
}

/// Where the router reaches the proxy: its own loopback, through the SSH session.
const PROXY_PORT: u32 = 18000;
const PROXY_PER_REQUEST: usize = 3 * 1024 * 1024;
const PROXY_TOTAL: usize = 4 * 1024 * 1024;
/// What setup may use of mobile data in the worst case, rounded up, for the notice.
pub const PROXY_DATA_USE_MB: u32 = 3;

struct Tunnel { proxy: PackageProxy, uplink: Uplink }
type TunnelSlot = Arc<Mutex<Option<Arc<Tunnel>>>>;

struct HostVerifier { expected: Option<String>, seen: Arc<Mutex<Option<String>>>, tunnel: TunnelSlot }
impl client::Handler for HostVerifier {
    type Error = russh::Error;
    async fn server_channel_open_forwarded_tcpip(&mut self, channel: russh::Channel<client::Msg>, _address: &str, port: u32,
        _originator: &str, _originator_port: u32, reply: client::ChannelOpenHandle, _session: &mut client::Session) -> Result<(), Self::Error> {
        let tunnel = self.tunnel.lock().unwrap_or_else(|e| e.into_inner()).clone();
        match tunnel {
            Some(tunnel) if port == PROXY_PORT => {
                reply.accept().await;
                tokio::spawn(async move { tunnel.proxy.serve(channel.into_stream(), &tunnel.uplink).await; });
            }
            _ => reply.reject(russh::ChannelOpenFailure::AdministrativelyProhibited).await,
        }
        Ok(())
    }
    async fn check_server_key(&mut self, key: &russh::keys::PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        let fingerprint = key.public_key().fingerprint(russh::keys::HashAlg::Sha256).to_string();
        *self.seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(fingerprint.clone());
        Ok(self.expected.as_deref() == Some(&fingerprint))
    }
}

fn parse_feeds(stdout: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(stdout);
    let hosts: Vec<String> = text.lines().find_map(|l| l.strip_prefix("CELLBRIDGE-FEEDS:"))
        .and_then(|json| serde_json::from_str(json).ok()).unwrap_or_default();
    hosts.into_iter().filter(|h| !h.is_empty() && h.len() < 254 && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')).collect()
}

struct CommandResult { code: u32, stdout: Vec<u8> }

async fn command(handle: &client::Handle<HostVerifier>, text: &str, input: Option<&str>, progress: &Progress) -> Result<CommandResult, String> {
    let mut channel = handle.channel_open_session().await.map_err(|_| "SSH command channel failed")?;
    channel.exec(true, text).await.map_err(|_| "Router refused the setup command")?;
    if let Some(input) = input {
        channel.data(input.as_bytes()).await.map_err(|_| "Script upload failed")?;
    }
    channel.eof().await.map_err(|_| "SSH command input failed")?;
    let mut stdout = Vec::new();
    let mut decoder = LogDecoder::default();
    let mut code = None;
    while let Some(message) = channel.wait().await {
        match message {
            ChannelMsg::Data { data } => {
                if stdout.len() + data.len() > 65536 { return Err("Unexpectedly large router response".into()); }
                stdout.extend_from_slice(&data);
            }
            ChannelMsg::ExtendedData { data, .. } => {
                for line in decoder.push(&data) {
                    push_log(&mut progress.lock().unwrap_or_else(|e| e.into_inner()), line);
                }
            }
            ChannelMsg::ExitStatus { exit_status } => code = Some(exit_status),
            ChannelMsg::Failure => return Err("Router refused a setup operation".into()),
            ChannelMsg::Close => break,
            _ => {},
        }
    }
    for line in decoder.push(b"\n") { push_log(&mut progress.lock().unwrap_or_else(|e| e.into_inner()), line); }
    Ok(CommandResult { code: code.ok_or("SSH connection ended before the script reported an exit status; retry reuses this phone")?, stdout })
}

const SCRIPTS: [(&str, &str); 4] = [
    ("cellbridge-setup.sh", include_str!("../../../router/cellbridge-setup.sh")),
    ("cellbridge-failover.sh", include_str!("../../../router/cellbridge-failover.sh")),
    ("cellbridge-revert.sh", include_str!("../../../router/cellbridge-revert.sh")),
    ("cellbridge-provision.sh", include_str!("../../../router/cellbridge-provision.sh")),
];

async fn run(socket: TcpStream, request: Request, progress: Progress, uplink: Uplink) -> Result<(), String> {
    let seen = Arc::new(Mutex::new(None));
    let stream = tokio::net::TcpStream::from_std(socket).map_err(|_| "Could not adopt Wi-Fi socket")?;
    let tunnel: TunnelSlot = Arc::default();
    let verifier = HostVerifier { expected: request.expected_fingerprint.clone(), seen: seen.clone(), tunnel: tunnel.clone() };
    let config = Arc::new(client::Config { inactivity_timeout: Some(Duration::from_secs(120)), ..Default::default() });
    let connection = timeout(Duration::from_secs(25), client::connect_stream(config, stream, verifier)).await;
    let mut handle = match connection {
        Ok(Ok(handle)) => handle,
        _ => {
            let fingerprint = seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if let Some(fingerprint) = fingerprint {
                if request.expected_fingerprint.is_none() {
                    let mut snapshot = progress.lock().unwrap_or_else(|e| e.into_inner());
                    snapshot.state = "hostKey".into();
                    snapshot.fingerprint = Some(fingerprint);
                    push_log(&mut snapshot, "Confirm the router SSH fingerprint before sending login details".into());
                    return Ok(());
                }
                if request.expected_fingerprint.as_ref() != Some(&fingerprint) { return Err("Router SSH host key has changed; verify the router from a PC".into()); }
            }
            return Err("SSH handshake failed; check router address, port and Wi-Fi".into());
        }
    };
    let auth = timeout(Duration::from_secs(25), handle.authenticate_password(request.username.clone(), request.password.clone())).await
        .map_err(|_| "SSH login timed out")?.map_err(|_| "SSH authentication failed")?;
    if !auth.success() { return Err("SSH login rejected; check username/password and root access".into()); }

    stage(&progress, "uploading", "Uploading bundled CellBridge scripts over Wi-Fi…");
    let root = timeout(Duration::from_secs(20), command(&handle, "id -u", None, &progress)).await.map_err(|_| "Router access check timed out")??;
    if root.code != 0 || root.stdout.as_slice() != b"0\n" { return Err("Router setup requires an OpenWrt root account".into()); }
    let dir = command(&handle, "umask 077; mktemp -d /tmp/cellbridge-app.XXXXXXXX", None, &progress).await?;
    let path = String::from_utf8(dir.stdout).map_err(|_| "Invalid staging directory")?;
    let path = path.trim().to_string();
    if dir.code != 0 || !path.starts_with("/tmp/cellbridge-app.") || path.len() > 100 ||
        !path.chars().all(|ch| ch.is_ascii_alphanumeric() || "/.-".contains(ch)) { return Err("Could not create a private router staging directory".into()); }

    // Everything after the staging directory exists runs inside this block so
    // the directory is always removed, including on early `?` returns.
    let outcome = async {
        for (name, contents) in SCRIPTS {
            let result = command(&handle, &format!("umask 077; cat > {path}/{name}"), Some(contents), &progress).await?;
            if result.code != 0 { return Err(format!("Could not upload {name}")); }
        }
        if request.mode == Mode::Phones { return manage(&handle, &path, &request, &progress).await; }
        stage(&progress, "checkingInternet", "Checking router internet before changing its configuration…");
        let check = command(&handle, &format!("sh {path}/cellbridge-provision.sh check-internet"), None, &progress).await?;
        let mut proxy_env = String::new();
        if check.code == 75 {
            // No router internet and packages are missing: this phone can relay the downloads.
            let feeds = command(&handle, &format!("sh {path}/cellbridge-provision.sh feeds"), None, &progress).await?;
            let hosts = if feeds.code == 0 { parse_feeds(&feeds.stdout) } else { Vec::new() };
            let mut online = false;
            for host in &hosts { if (uplink.reachable)(host.clone()).await { online = true; break; } }
            if hosts.is_empty() {
                stage(&progress, "waitingForInternet", "Router internet is unavailable. Restore it, then tap Retry.");
                return Ok(());
            }
            if !online {
                stage(&progress, "waitingForInternet", "Router internet is unavailable and this phone has no mobile data to share. Turn on mobile data or restore router internet, then tap Retry.");
                return Ok(());
            }
            *tunnel.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(Tunnel {
                proxy: PackageProxy::new(hosts, PROXY_PER_REQUEST, PROXY_TOTAL), uplink }));
            handle.tcpip_forward("127.0.0.1", PROXY_PORT).await.map_err(|_| "Router refused the download tunnel; restore router internet and retry")?;
            proxy_env = format!("CELLBRIDGE_PROXY=http://127.0.0.1:{PROXY_PORT} ");
            stage(&progress, "checkingInternet", "Router has no internet. Downloading its packages through this phone's mobile data (up to about 3 MB).");
        } else
        if check.code != 0 { return Err("Router internet check failed; inspect the output above".into()); }
        stage(&progress, "listingPhones", "Looking up the phones already on this router…");
        let listing = command(&handle, &format!("sh {path}/cellbridge-provision.sh list-phones '{}'", request.phone_public_key), None, &progress).await?;
        if listing.code != 0 { return Err("Could not read the router's phone list; inspect the output above".into()); }
        let (phones, stale) = parse_listing(&listing.stdout)?;
        // This phone's own entry is reused by key, so it never needs a choice.
        let replace = if phones.is_empty() || phones.iter().any(|p| p.current) { None } else {
            match request.phone_choice.as_deref() {
                None => {
                    let mut snapshot = progress.lock().unwrap_or_else(|e| e.into_inner());
                    snapshot.phone_options = Some(phone_choice(&phones, &stale));
                    snapshot.state = "choosePhone".into();
                    push_log(&mut snapshot, "Choose whether to add this phone or replace one on the router".into());
                    return Ok(());
                }
                Some("new") => None,
                Some(target) if target.strip_prefix("repair-").is_some_and(|slot| stale.iter().any(|s| s == slot)) => {
                    let slot = &target["repair-".len()..];
                    stage(&progress, "registering", &format!("Removing the unfinished {slot} an earlier setup left behind…"));
                    let repaired = command(&handle, &format!("sh {path}/cellbridge-provision.sh repair {slot}"), None, &progress).await?;
                    if repaired.code != 0 { return Err(format!("Could not repair {slot}; inspect the output above")); }
                    None
                }
                Some(target) if phones.iter().any(|p| p.interface == target) => Some(target.to_string()),
                Some(_) => return Err("The phone chosen to replace is no longer on the router; start setup again".into()),
            }
        };
        stage(&progress, "registering", "Installing dependencies and registering this phone…");
        // A name needs the replace slot argument before it; `-` means none.
        let target = match (&replace, &request.phone_name) {
            (Some(r), Some(n)) => format!(" {r} {n}"),
            (Some(r), None) => format!(" {r}"),
            (None, Some(n)) => format!(" - {n}"),
            (None, None) => String::new(),
        };
        // A phone already on the router keeps the priority it has, so a retry in a new
        // session cannot collide with another phone's.
        let priority = phones.iter().find(|p| p.current).filter(|p| (1..=10).contains(&p.priority)).map_or(request.priority, |p| p.priority as u8);
        let result = command(&handle, &format!("{proxy_env}sh {path}/cellbridge-provision.sh register '{}' {priority}{target}", request.phone_public_key), None, &progress).await?;
        match result.code {
            0 => {
                let settings = parse_result(&result.stdout, &request.phone_public_key)?;
                let mut snapshot = progress.lock().unwrap_or_else(|e| e.into_inner());
                snapshot.result = Some(settings);
                snapshot.state = "success".into();
                push_log(&mut snapshot, "Router setup complete. Phone settings received.".into());
                Ok(())
            }
            75 => { stage(&progress, "waitingForInternet", "Router lost internet. Restore it, then tap Retry."); Ok(()) }
            code => Err(format!("Router setup exited with code {code}; inspect the output above. Retry reuses this phone.")),
        }
    }.await;

    let _ = timeout(Duration::from_secs(3), command(&handle, &format!("rm -rf {path}"), None, &progress)).await;
    let _ = handle.disconnect(russh::Disconnect::ByApplication, "", "").await;
    outcome
}

/// The Phones screen's job: make one change if asked, then list the router's phones.
async fn manage(handle: &client::Handle<HostVerifier>, path: &str, request: &Request, progress: &Progress) -> Result<(), String> {
    // With this device's key the router marks its own entry as `current`.
    let own = if valid_key(&request.phone_public_key) { format!(" '{}'", request.phone_public_key) } else { String::new() };
    let list = || async {
        let listing = command(handle, &format!("sh {path}/cellbridge-provision.sh list-phones{own}"), None, progress).await?;
        if listing.code != 0 { return Err("Could not read the router's phone list; inspect the output above".to_string()); }
        parse_listing(&listing.stdout)
    };
    stage(progress, "listingPhones", "Reading the phones on this router…");
    let (phones, stale) = list().await?;
    if let Some(edit) = &request.edit {
        match edit {
            Edit::Update { interface, priority, name } => {
                if !phones.iter().any(|p| &p.interface == interface) { return Err(format!("{interface} is no longer a phone on this router")); }
                if !(1..=10).contains(priority) { return Err("Priority must be from 1 to 10".into()); }
                if !valid_name(name) { return Err("A phone name can use letters, digits, dot, dash and underscore".into()); }
                if phones.iter().any(|p| &p.interface != interface && p.priority == u32::from(*priority)) {
                    return Err(format!("Priority {priority} is already used by another phone"));
                }
                stage(progress, "updating", &format!("Saving {interface}…"));
                let done = command(handle, &format!("sh {path}/cellbridge-provision.sh set-phone {interface} {priority} {name}"), None, progress).await?;
                if done.code != 0 { return Err(format!("Could not save {interface}; inspect the output above")); }
            }
            Edit::Reorder { order } => {
                let mut asked: Vec<&str> = order.iter().map(String::as_str).collect();
                let mut have: Vec<&str> = phones.iter().map(|p| p.interface.as_str()).collect();
                asked.sort_unstable();
                have.sort_unstable();
                if asked != have { return Err("The new order must list every phone on the router once; reload and try again".into()); }
                stage(progress, "updating", "Saving the new order…");
                let done = command(handle, &format!("sh {path}/cellbridge-provision.sh reorder {}", order.join(" ")), None, progress).await?;
                if done.code != 0 { return Err("Could not save the new order; inspect the output above".into()); }
            }
            Edit::Repair { interface } => {
                if !stale.iter().any(|s| s == interface) { return Err(format!("{interface} is not an unfinished setup; nothing was changed")); }
                stage(progress, "updating", &format!("Removing the unfinished {interface}…"));
                let done = command(handle, &format!("sh {path}/cellbridge-provision.sh repair {interface}"), None, progress).await?;
                if done.code != 0 { return Err(format!("Could not repair {interface}; inspect the output above")); }
            }
        }
    }
    let (phones, stale) = if request.edit.is_some() { list().await? } else { (phones, stale) };
    let mut snapshot = progress.lock().unwrap_or_else(|e| e.into_inner());
    snapshot.phones = Some(PhonesView { phones, stale });
    snapshot.state = "phones".into();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "hSDwCYkwp1R0i33ctD73Wg2/Og0mOBr066SpjqqbTmo=";
    const PSK: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

    fn payload_for(phone_key: &str) -> String {
        format!("CELLBRIDGE1:{{\"address\":\"10.10.10.2/24\",\"peerPublicKey\":\"{KEY}\",\"presharedKey\":\"{PSK}\",\"endpoint\":\"192.168.8.1:51820\",\"mtu\":1420,\"phonePublicKey\":\"{phone_key}\"}}\n")
    }

    fn payload() -> String {
        payload_for(KEY)
    }

    #[test]
    fn result_requires_one_framed_payload_for_the_correct_phone() {
        let settings = parse_result(payload().as_bytes(), KEY).unwrap();
        assert_eq!(settings.address, "10.10.10.2/24");
        assert!(parse_result(payload().as_bytes(), PSK).is_err());
        assert!(parse_result(format!("{}{}", payload(), payload()).as_bytes(), KEY).is_err());
        assert!(parse_result(b"installation complete", KEY).is_err());
        assert!(parse_result(payload().replace("10.10.10.2/24", "garbage").as_bytes(), KEY).is_err());
    }

    #[test]
    fn log_decoder_redacts_secrets_across_chunks_and_bounds_long_lines() {
        let mut lines = LogDecoder::default();
        let mut visible = lines.push(b"Installing tools\nPrivateKey = AAA");
        visible.extend(lines.push(format!("{}\nCELLBRIDGE1:secret\nDone\n", &PSK[3..]).as_bytes()));
        let joined = visible.join("\n");
        assert!(joined.contains("Installing tools"));
        assert!(joined.contains("Done"));
        assert!(!joined.contains(PSK));
        assert!(!joined.contains("CELLBRIDGE1:secret"));
        assert!(lines.push(&vec![b'x'; 100_000]).is_empty());
        assert!(lines.buffer.len() <= 8192);
    }

    struct TestServer {
        calls: Arc<Mutex<Vec<String>>>,
        auths: Arc<std::sync::atomic::AtomicUsize>,
        offline: bool,
        /// JSON array body the fake router returns for `list-phones`.
        phones: String,
        /// JSON array of unfinished slots the fake router reports.
        stale: String,
        /// JSON array of feed hosts the fake router returns for `feeds`.
        feeds: String,
        /// When set, register asks the app (through the reverse tunnel) for this URL.
        tunnel_get: Option<String>,
        forwards: Arc<Mutex<Vec<String>>>,
        tunnel_replies: Arc<Mutex<Vec<String>>>,
        uploads: std::collections::HashMap<russh::ChannelId, usize>,
    }

    impl russh::server::Handler for TestServer {
        type Error = russh::Error;
        async fn auth_password(&mut self, user: &str, password: &str) -> Result<russh::server::Auth, Self::Error> {
            self.auths.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            assert_eq!(user, "root");
            assert_eq!(password, "session-only-password");
            Ok(russh::server::Auth::Accept)
        }
        async fn channel_open_session(&mut self, _channel: russh::Channel<russh::server::Msg>, reply: russh::server::ChannelOpenHandle, _session: &mut russh::server::Session) -> Result<(), Self::Error> {
            reply.accept().await;
            Ok(())
        }
        async fn exec_request(&mut self, channel: russh::ChannelId, data: &[u8], session: &mut russh::server::Session) -> Result<(), Self::Error> {
            let cmd = String::from_utf8_lossy(data).into_owned();
            self.calls.lock().unwrap().push(cmd.clone());
            session.channel_success(channel)?;
            let (output, code) = if cmd == "id -u" { ("0\n".to_string(), 0) }
                else if cmd.contains("mktemp") { ("/tmp/cellbridge-app.test1234\n".into(), 0) }
                else if cmd.contains("cat >") { self.uploads.insert(channel, 0); return Ok(()); }
                else if cmd.ends_with("check-internet") { (String::new(), if self.offline {75} else {0}) }
                else if cmd.ends_with(" feeds") { (format!("CELLBRIDGE-FEEDS:{}\n", self.feeds), 0) }
                else if cmd.contains(" list-phones") { (format!("CELLBRIDGE-PHONES:{{\"phones\":{},\"stale\":{}}}\n", self.phones, self.stale), 0) }
                else if cmd.contains(" register ") {
                    if let (true, Some(target)) = (cmd.contains("CELLBRIDGE_PROXY="), self.tunnel_get.clone()) {
                        // Behave like opkg on the router: ask the tunnelled proxy for a package.
                        // Done off the message loop, which must keep running to carry the reply.
                        let handle = session.handle();
                        let replies = self.tunnel_replies.clone();
                        let key = cmd.split('\'').nth(1).unwrap_or(KEY).to_string();
                        tokio::spawn(async move {
                            let mut tunnel = handle.channel_open_forwarded_tcpip("127.0.0.1", 18000, "127.0.0.1", 1).await.unwrap();
                            tunnel.data(format!("GET {target} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).await.unwrap();
                            let mut reply = Vec::new();
                            while let Some(message) = tunnel.wait().await {
                                match message { ChannelMsg::Data { data } => reply.extend_from_slice(&data), ChannelMsg::Eof | ChannelMsg::Close => break, _ => {} }
                            }
                            replies.lock().unwrap().push(String::from_utf8_lossy(&reply).into_owned());
                            let _ = handle.data(channel, payload_for(&key).into_bytes()).await;
                            let _ = handle.exit_status_request(channel, 0).await;
                            let _ = handle.eof(channel).await;
                            let _ = handle.close(channel).await;
                        });
                        return Ok(());
                    }
                    // Echo the caller's own public key, exactly as the real
                    // router does, so the app can complete a full success path.
                    let key = cmd.split('\'').nth(1).unwrap_or(KEY).to_string();
                    session.extended_data(channel, 1, format!("Installing tools\nPresharedKey = {PSK}\nDone\n").into_bytes())?;
                    (payload_for(&key), 0)
                } else { (String::new(), 0) };
            if !output.is_empty() { session.data(channel, output.into_bytes())?; }
            session.exit_status_request(channel, code)?;
            session.eof(channel)?;
            session.close(channel)?;
            Ok(())
        }
        async fn tcpip_forward(&mut self, address: &str, port: &mut u32, _session: &mut russh::server::Session) -> Result<bool, Self::Error> {
            self.forwards.lock().unwrap().push(format!("{address}:{port}"));
            Ok(true)
        }
        async fn data(&mut self, channel: russh::ChannelId, data: &[u8], _session: &mut russh::server::Session) -> Result<(), Self::Error> {
            if let Some(size) = self.uploads.get_mut(&channel) { *size += data.len(); } // other channels are the download tunnel
            Ok(())
        }
        async fn channel_eof(&mut self, channel: russh::ChannelId, session: &mut russh::server::Session) -> Result<(), Self::Error> {
            if let Some(size) = self.uploads.remove(&channel) {
                assert!(size > 20);
                session.exit_status_request(channel, 0)?;
                session.eof(channel)?;
                session.close(channel)?;
            }
            Ok(())
        }
    }

    /// What the fake router is like.
    struct World { offline: bool, phones: String, stale: String, feeds: String, tunnel_get: Option<String> }
    impl Default for World {
        fn default() -> Self { Self { offline: false, phones: "[]".into(), stale: "[]".into(), feeds: "[]".into(), tunnel_get: None } }
    }
    struct Outcome {
        result: Result<(), String>, state: Snapshot, auths: usize, commands: Vec<String>,
        forwards: Vec<String>, tunnel_replies: Vec<String>,
    }

    /// A stand-in for this device's own internet.
    fn uplink(reachable: bool, body: &'static [u8], fetched: Arc<Mutex<Vec<String>>>) -> Uplink {
        Uplink::new(
            move |url, _max| { let fetched = fetched.clone(); Box::pin(async move { fetched.lock().unwrap().push(url); Ok(body.to_vec()) }) },
            move |_host| Box::pin(async move { reachable }),
        )
    }
    fn no_uplink() -> Uplink { uplink(false, b"", Arc::default()) }

    async fn exercise_ssh(trusted: bool, offline: bool) -> (Snapshot, usize, Vec<String>) {
        let (result, state, auths, commands) = exercise_phones(trusted, offline, "[]", None).await;
        result.unwrap();
        (state, auths, commands)
    }

    async fn exercise_phones(trusted: bool, offline: bool, phones: &str, choice: Option<&str>)
        -> (Result<(), String>, Snapshot, usize, Vec<String>) {
        let world = World { offline, phones: phones.into(), ..World::default() };
        let o = exercise(trusted, world, choice, no_uplink()).await;
        (o.result, o.state, o.auths, o.commands)
    }

    /// Runs the whole job against a fake router and returns the job's own
    /// result, so refusals can be asserted too.
    async fn exercise(trusted: bool, world: World, choice: Option<&str>, uplink: Uplink) -> Outcome {
        exercise_with(trusted, world, uplink, |r| r.phone_choice = choice.map(String::from)).await
    }

    async fn exercise_with(trusted: bool, world: World, uplink: Uplink, change: impl FnOnce(&mut Request)) -> Outcome {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let key = russh::keys::PrivateKey::random(&mut rand::rng(), russh::keys::Algorithm::Ed25519).unwrap();
        let fingerprint = key.public_key().fingerprint(russh::keys::HashAlg::Sha256).to_string();
        let config = Arc::new(russh::server::Config { keys: vec![key], ..Default::default() });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        socket.set_nonblocking(true).unwrap();
        let auths = Arc::new(AtomicUsize::new(0));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let forwards = Arc::new(Mutex::new(Vec::new()));
        let tunnel_replies = Arc::new(Mutex::new(Vec::new()));
        let handler = TestServer { auths: auths.clone(), calls: calls.clone(), offline: world.offline, phones: world.phones, stale: world.stale,
            feeds: world.feeds, tunnel_get: world.tunnel_get, forwards: forwards.clone(), tunnel_replies: tunnel_replies.clone(),
            uploads: Default::default() };
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            if let Ok(session) = russh::server::run_stream(config, socket, handler).await { let _ = session.await; }
        });
        let mut request = Request { username: "root".into(), password: "session-only-password".into(), priority: 1,
            phone_public_key: KEY.into(), phone_name: None, expected_fingerprint: trusted.then_some(fingerprint),
            mode: Mode::Register, edit: None, phone_choice: None };
        change(&mut request);
        let progress = Arc::new(Mutex::new(Snapshot::default()));
        let result = timeout(Duration::from_secs(15), run(socket, request, progress.clone(), uplink)).await.unwrap();
        server.abort();
        let state = progress.lock().unwrap().clone();
        let commands = calls.lock().unwrap().clone();
        let forwards = forwards.lock().unwrap().clone();
        let tunnel_replies = tunnel_replies.lock().unwrap().clone();
        Outcome { result, state, auths: auths.load(Ordering::SeqCst), commands, forwards, tunnel_replies }
    }

    const FEEDS: &str = "[\"fw.gl-inet.com\"]";
    const PACKAGE: &str = "https://fw.gl-inet.com/releases/a.ipk";

    #[tokio::test]
    async fn an_offline_router_with_missing_packages_registers_through_the_phone() {
        let fetched = Arc::new(Mutex::new(Vec::new()));
        let world = World { offline: true, feeds: FEEDS.into(), tunnel_get: Some(PACKAGE.into()), ..World::default() };
        let o = exercise(true, world, None, uplink(true, b"ipk-bytes", fetched.clone())).await;
        o.result.unwrap();
        assert_eq!(o.state.state, "success");
        let register = o.commands.iter().find(|c| c.contains(" register '")).unwrap();
        let port = o.forwards[0].strip_prefix("127.0.0.1:").unwrap().to_string();
        assert!(register.starts_with(&format!("CELLBRIDGE_PROXY=http://127.0.0.1:{port} sh ")), "{register}");
        assert_eq!(o.forwards.len(), 1);
        assert!(o.tunnel_replies[0].starts_with("HTTP/1.1 200"), "{}", o.tunnel_replies[0]);
        assert!(o.tunnel_replies[0].ends_with("ipk-bytes"));
        assert_eq!(*fetched.lock().unwrap(), [PACKAGE]);
        let logs = o.state.logs.into_iter().collect::<Vec<_>>().join("\n");
        assert!(logs.contains("mobile data") && logs.contains("3 MB"), "{logs}");
    }

    #[tokio::test]
    async fn only_the_routers_own_feed_hosts_can_be_fetched_through_the_tunnel() {
        let fetched = Arc::new(Mutex::new(Vec::new()));
        let world = World { offline: true, feeds: FEEDS.into(), tunnel_get: Some("https://evil.example/x".into()), ..World::default() };
        let o = exercise(true, world, None, uplink(true, b"secret", fetched.clone())).await;
        o.result.unwrap();
        assert!(o.tunnel_replies[0].starts_with("HTTP/1.1 403"), "{}", o.tunnel_replies[0]);
        assert!(fetched.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_router_with_internet_never_opens_the_tunnel() {
        let world = World { feeds: FEEDS.into(), tunnel_get: Some(PACKAGE.into()), ..World::default() };
        let o = exercise(true, world, None, uplink(true, b"x", Arc::default())).await;
        o.result.unwrap();
        assert_eq!(o.state.state, "success");
        assert!(o.forwards.is_empty() && o.tunnel_replies.is_empty());
        assert!(!o.commands.iter().any(|c| c.ends_with(" feeds") || c.contains("CELLBRIDGE_PROXY")));
    }

    #[tokio::test]
    async fn without_mobile_data_the_job_waits_instead_of_registering() {
        let world = World { offline: true, feeds: FEEDS.into(), ..World::default() };
        let o = exercise(true, world, None, uplink(false, b"", Arc::default())).await;
        o.result.unwrap();
        assert_eq!(o.state.state, "waitingForInternet");
        assert!(o.forwards.is_empty());
        assert!(!o.commands.iter().any(|c| c.contains(" register ")));
        let logs = o.state.logs.into_iter().collect::<Vec<_>>().join("\n");
        assert!(logs.contains("mobile data"), "{logs}");
    }

    #[tokio::test]
    async fn a_router_with_no_package_feeds_just_waits() {
        let world = World { offline: true, ..World::default() };
        let o = exercise(true, world, None, uplink(true, b"x", Arc::default())).await;
        o.result.unwrap();
        assert_eq!(o.state.state, "waitingForInternet");
        assert!(o.forwards.is_empty());
    }

    fn phone(interface: &str, priority: u32, current: bool) -> String {
        format!("{{\"interface\":\"{interface}\",\"priority\":{priority},\"label\":\"\",\"handshakeAgeSeconds\":null,\"current\":{current}}}")
    }
    fn phones(entries: &[String]) -> String { format!("[{}]", entries.join(",")) }

    #[tokio::test]
    async fn a_router_with_phones_pauses_for_a_choice_before_registering() {
        let list = phones(&[phone("wg0", 5, false), phone("wg1", 7, false)]);
        let (result, state, _, commands) = exercise_phones(true, false, &list, None).await;
        result.unwrap();
        assert_eq!(state.state, "choosePhone");
        let shown = state.phone_options.unwrap();
        assert_eq!(shown.options.iter().map(|o| (o.choice.as_str(), o.priority)).collect::<Vec<_>>(),
            [("new", None), ("wg0", Some(5)), ("wg1", Some(7))]);
        assert_eq!(shown.default_choice, "new");
        assert!(state.result.is_none());
        assert!(!commands.iter().any(|c| c.contains(" register ")));
        assert!(commands.iter().any(|c| c.contains(&format!("list-phones '{KEY}'"))));
        assert!(commands.last().unwrap().starts_with("rm -rf"), "staged scripts are removed while paused");
    }

    #[tokio::test]
    async fn adding_a_new_phone_registers_without_a_replace_target() {
        let list = phones(&[phone("wg0", 5, false)]);
        let (result, state, _, commands) = exercise_phones(true, false, &list, Some("new")).await;
        result.unwrap();
        assert_eq!(state.state, "success");
        assert!(commands.iter().any(|c| c.contains("register '") && c.ends_with(" 1")));
    }

    #[tokio::test]
    async fn replacing_a_phone_registers_into_its_slot() {
        let list = phones(&[phone("wg0", 5, false), phone("wg1", 7, false)]);
        let (result, state, _, commands) = exercise_phones(true, false, &list, Some("wg1")).await;
        result.unwrap();
        assert_eq!(state.state, "success");
        assert!(commands.iter().any(|c| c.contains("register '") && c.ends_with(" 1 wg1")));
    }

    #[tokio::test]
    async fn replacing_a_phone_that_left_the_router_is_refused() {
        let list = phones(&[phone("wg0", 5, false)]);
        let (result, state, _, commands) = exercise_phones(true, false, &list, Some("wg5")).await;
        assert!(result.unwrap_err().contains("no longer on the router"));
        assert!(state.result.is_none());
        assert!(!commands.iter().any(|c| c.contains(" register ")));
    }

    #[tokio::test]
    async fn a_phone_that_is_already_registered_needs_no_choice() {
        let list = phones(&[phone("wg0", 5, false), phone("wg1", 7, true)]);
        let (result, state, _, commands) = exercise_phones(true, false, &list, None).await;
        result.unwrap();
        assert_eq!(state.state, "success");
        assert!(commands.iter().any(|c| c.contains("register '") && c.ends_with(" 7")));
    }

    fn named(interface: &str, priority: u32, label: &str) -> String {
        format!("{{\"interface\":\"{interface}\",\"priority\":{priority},\"label\":\"{label}\",\"handshakeAgeSeconds\":null,\"current\":false}}")
    }

    #[tokio::test]
    async fn registering_sends_the_phone_name_after_the_replace_slot_or_a_dash() {
        let list = phones(&[phone("wg0", 5, false), phone("wg1", 7, false)]);
        let o = exercise_with(true, World { phones: list.clone(), ..World::default() }, no_uplink(), |r| { r.phone_choice = Some("new".into()); r.phone_name = Some("Pixel-8".into()); }).await;
        o.result.unwrap();
        assert!(o.commands.iter().any(|c| c.contains("register '") && c.ends_with(" 1 - Pixel-8")), "{:?}", o.commands);
        let o = exercise_with(true, World { phones: list, ..World::default() }, no_uplink(), |r| { r.phone_choice = Some("wg1".into()); r.phone_name = Some("Pixel-8".into()); }).await;
        o.result.unwrap();
        assert!(o.commands.iter().any(|c| c.contains("register '") && c.ends_with(" 1 wg1 Pixel-8")));
    }

    #[test]
    fn device_names_become_names_the_router_accepts() {
        assert_eq!(sanitize_name("Pixel 8 Pro").as_deref(), Some("Pixel-8-Pro"));
        assert_eq!(sanitize_name("  iPlay60 mini Turbo ").as_deref(), Some("iPlay60-mini-Turbo"));
        assert_eq!(sanitize_name("Bob's phone; rm -rf /").as_deref(), Some("Bob-s-phone--rm--rf"));
        assert_eq!(sanitize_name("???"), None);
        assert!(sanitize_name(&"a".repeat(200)).unwrap().len() <= 64);
        assert!(valid_name("Pixel-8") && !valid_name("bad name") && !valid_name(""));
    }

    #[tokio::test]
    async fn an_unfinished_slot_is_offered_for_repair_and_repairing_runs_before_the_add() {
        let world = || World { phones: phones(&[phone("wg0", 5, false)]), stale: "[\"wg1\"]".into(), ..World::default() };
        let o = exercise_with(true, world(), no_uplink(), |_| {}).await;
        o.result.unwrap();
        let shown = o.state.phone_options.unwrap();
        let repair = shown.options.iter().find(|x| x.choice == "repair-wg1").unwrap();
        assert!(repair.stale && repair.enabled);
        assert_eq!(shown.default_choice, "new");
        let o = exercise_with(true, world(), no_uplink(), |r| r.phone_choice = Some("repair-wg1".into())).await;
        o.result.unwrap();
        assert_eq!(o.state.state, "success");
        let repair_at = o.commands.iter().position(|c| c.ends_with("cellbridge-provision.sh repair wg1")).expect("repair ran");
        let register_at = o.commands.iter().position(|c| c.contains("register '")).unwrap();
        assert!(repair_at < register_at);
        assert!(o.commands[register_at].ends_with(" 1"), "added as a new phone, not a replacement");
    }

    #[tokio::test]
    async fn repairing_a_slot_the_router_does_not_call_unfinished_is_refused() {
        let world = World { phones: phones(&[phone("wg0", 5, false)]), stale: "[]".into(), ..World::default() };
        let o = exercise_with(true, world, no_uplink(), |r| r.phone_choice = Some("repair-wg1".into())).await;
        assert!(o.result.is_err());
        assert!(!o.commands.iter().any(|c| c.contains(" repair ") || c.contains("register '")));
    }

    fn phones_job(edit: Option<Edit>) -> impl FnOnce(&mut Request) {
        move |r| { r.mode = Mode::Phones; r.edit = edit; r.phone_public_key.clear(); r.priority = 0; }
    }
    fn two_phones() -> World {
        World { phones: phones(&[named("wg0", 1, "Pixel-8"), named("wg1", 2, "Tablet")]), stale: "[\"wg2\"]".into(), ..World::default() }
    }

    #[tokio::test]
    async fn the_phones_job_lists_phones_and_unfinished_slots_without_changing_anything() {
        let o = exercise_with(true, two_phones(), no_uplink(), phones_job(None)).await;
        o.result.unwrap();
        assert_eq!(o.state.state, "phones");
        let view = o.state.phones.unwrap();
        assert_eq!(view.phones.iter().map(|p| (p.interface.as_str(), p.label.as_str())).collect::<Vec<_>>(), [("wg0", "Pixel-8"), ("wg1", "Tablet")]);
        assert_eq!(view.stale, ["wg2"]);
        assert!(!o.commands.iter().any(|c| c.contains("check-internet") || c.contains(" register ") || c.contains("set-phone") || c.contains(" repair ")));
    }

    #[tokio::test]
    async fn the_phones_job_sends_this_devices_key_so_the_router_can_mark_it() {
        let o = exercise_with(true, two_phones(), no_uplink(), |r| { r.mode = Mode::Phones; r.priority = 0; }).await;
        o.result.unwrap();
        assert!(o.commands.iter().any(|c| c.ends_with(&format!("list-phones '{KEY}'"))), "{:?}", o.commands);
        let o = exercise_with(true, two_phones(), no_uplink(), phones_job(None)).await;
        o.result.unwrap();
        assert!(o.commands.iter().any(|c| c.ends_with("list-phones")), "no key, no argument");
    }

    #[tokio::test]
    async fn updating_a_phone_saves_it_then_lists_again() {
        let edit = Edit::Update { interface: "wg1".into(), priority: 4, name: "Kitchen-tablet".into() };
        let o = exercise_with(true, two_phones(), no_uplink(), phones_job(Some(edit))).await;
        o.result.unwrap();
        assert_eq!(o.state.state, "phones");
        let save = o.commands.iter().position(|c| c.ends_with("set-phone wg1 4 Kitchen-tablet")).expect("saved");
        assert!(o.commands[save + 1..].iter().any(|c| c.contains("list-phones")), "lists again after saving");
    }

    #[tokio::test]
    async fn a_priority_another_phone_holds_a_bad_name_and_a_missing_phone_are_refused_before_the_router_is_touched() {
        for (edit, wanted) in [
            (Edit::Update { interface: "wg1".into(), priority: 1, name: "Tablet".into() }, "already used"),
            (Edit::Update { interface: "wg1".into(), priority: 11, name: "Tablet".into() }, "1 to 10"),
            (Edit::Update { interface: "wg1".into(), priority: 3, name: "bad name".into() }, "letters"),
            (Edit::Update { interface: "wg5".into(), priority: 3, name: "x".into() }, "no longer"),
            (Edit::Repair { interface: "wg1".into() }, "nothing was changed"),
        ] {
            let o = exercise_with(true, two_phones(), no_uplink(), phones_job(Some(edit))).await;
            assert!(o.result.unwrap_err().contains(wanted), "{wanted}");
            assert!(!o.commands.iter().any(|c| c.contains("set-phone") || c.contains(" repair ")));
        }
    }

    #[tokio::test]
    async fn reordering_sends_the_whole_new_order_once_and_refuses_a_list_that_is_not_every_phone() {
        let o = exercise_with(true, two_phones(), no_uplink(), phones_job(Some(Edit::Reorder { order: vec!["wg1".into(), "wg0".into()] }))).await;
        o.result.unwrap();
        assert!(o.commands.iter().any(|c| c.ends_with("cellbridge-provision.sh reorder wg1 wg0")));
        for bad in [vec!["wg0"], vec!["wg0", "wg0"], vec!["wg0", "wg1", "wg2"], vec![]] {
            let order = bad.into_iter().map(String::from).collect();
            let o = exercise_with(true, two_phones(), no_uplink(), phones_job(Some(Edit::Reorder { order }))).await;
            assert!(o.result.unwrap_err().contains("every phone"));
            assert!(!o.commands.iter().any(|c| c.contains(" reorder ")));
        }
    }

    #[tokio::test]
    async fn repairing_from_the_phones_screen_removes_only_an_unfinished_slot() {
        let o = exercise_with(true, two_phones(), no_uplink(), phones_job(Some(Edit::Repair { interface: "wg2".into() }))).await;
        o.result.unwrap();
        assert!(o.commands.iter().any(|c| c.ends_with("cellbridge-provision.sh repair wg2")));
        assert_eq!(o.state.state, "phones");
    }

    #[test]
    fn a_listing_without_unfinished_slots_still_parses_and_a_bad_slot_name_is_refused() {
        assert!(parse_listing(b"CELLBRIDGE-PHONES:{\"phones\":[]}\n").unwrap().1.is_empty());
        assert_eq!(parse_listing(b"CELLBRIDGE-PHONES:{\"phones\":[],\"stale\":[\"wg1\"]}\n").unwrap().1, ["wg1"]);
        assert!(parse_listing(b"CELLBRIDGE-PHONES:{\"phones\":[],\"stale\":[\"eth0\"]}\n").is_err());
    }

    #[tokio::test]
    async fn a_phone_already_on_the_router_is_registered_again_with_the_priority_it_has() {
        let list = phones(&[phone("wg0", 1, false), phone("wg1", 4, true)]);
        let (result, _, _, commands) = exercise_phones(true, false, &list, None).await;
        result.unwrap();
        assert!(commands.iter().any(|c| c.contains("register '") && c.ends_with(" 4")), "{commands:?}");
    }

    fn entries(spec: &[(&str, u32)]) -> Vec<PhoneEntry> {
        spec.iter().map(|(i, p)| PhoneEntry { interface: (*i).into(), priority: *p, label: String::new(),
            handshake_age_seconds: None, current: false }).collect()
    }
    fn option<'a>(choice: &'a PhoneChoice, name: &str) -> &'a PhoneOption {
        choice.options.iter().find(|o| o.choice == name).unwrap()
    }

    #[test]
    fn each_choice_lists_only_the_priorities_it_can_take_up_to_the_slot_count() {
        let choice = phone_choice(&entries(&[("wg0", 1), ("wg1", 3)]), &["wg2".to_string()]);
        assert_eq!(option(&choice, "new").priorities, [2, 4, 5, 6, 7, 8]);
        assert_eq!(option(&choice, "wg1").priorities, [2, 3, 4, 5, 6, 7, 8], "a replaced phone may keep its own");
        assert_eq!(option(&choice, "repair-wg2").priorities, [2, 4, 5, 6, 7, 8]);
        let legacy = phone_choice(&entries(&[("wg0", 9), ("wg1", 2)]), &[]);
        assert_eq!(option(&legacy, "wg0").priorities, [1, 3, 4, 5, 6, 7, 8, 9], "a legacy priority stays selectable on its own phone");
        assert!(!option(&legacy, "new").priorities.contains(&9));
    }

    #[test]
    fn a_new_phone_goes_to_the_end_of_the_list() {
        let choice = phone_choice(&entries(&[("wg0", 1), ("wg1", 3)]), &[]);
        assert_eq!(option(&choice, "new").suggested_priority, 4, "after the last, not into the gap at 2");
        let full_top = phone_choice(&entries(&[("wg0", 1), ("wg1", 10)]), &[]);
        assert_eq!(option(&full_top, "new").suggested_priority, 2, "no room after 10: the lowest free");
    }

    #[test]
    fn options_suggest_a_free_priority_for_a_new_phone() {
        let choice = phone_choice(&entries(&[("wg0", 1), ("wg1", 2)]), &[]);
        assert_eq!(option(&choice, "new").suggested_priority, 3);
        assert!(option(&choice, "new").enabled);
        assert!(!choice.full);
        assert_eq!(choice.default_choice, "new");
    }

    #[test]
    fn replacing_keeps_the_old_priority_when_the_app_can_offer_it() {
        let choice = phone_choice(&entries(&[("wg0", 5), ("wg1", 7)]), &[]);
        assert_eq!(option(&choice, "wg1").suggested_priority, 7);
        assert_eq!(option(&choice, "wg0").suggested_priority, 5);
    }

    #[test]
    fn legacy_priorities_above_ten_get_the_lowest_free_one() {
        let phones: Vec<(String, u32)> = (0..8).map(|n| (format!("wg{n}"), 10 * (n + 1))).collect();
        let spec: Vec<(&str, u32)> = phones.iter().map(|(i, p)| (i.as_str(), *p)).collect();
        let choice = phone_choice(&entries(&spec), &[]);
        // wg1 has 20, which cannot be offered; 10 belongs to wg0, so 1 is the lowest free.
        assert_eq!(option(&choice, "wg1").suggested_priority, 1);
        // wg0 has 10, which can be offered and is its own.
        assert_eq!(option(&choice, "wg0").suggested_priority, 10);
    }

    #[test]
    fn a_full_router_cannot_add_and_defaults_to_the_first_phone() {
        let spec: Vec<(String, u32)> = (0..8).map(|n| (format!("wg{n}"), n + 1)).collect();
        let spec: Vec<(&str, u32)> = spec.iter().map(|(i, p)| (i.as_str(), *p)).collect();
        let choice = phone_choice(&entries(&spec), &[]);
        assert!(choice.full);
        assert_eq!(choice.limit, 8);
        assert!(!option(&choice, "new").enabled);
        assert!(option(&choice, "wg3").enabled);
        assert_eq!(choice.default_choice, "wg0");
    }

    #[test]
    fn the_chosen_option_is_remembered_across_starts_and_forgotten_on_demand() {
        let mut stored = None;
        assert_eq!(remember_choice(&mut stored, None), None);
        assert_eq!(remember_choice(&mut stored, Some("wg1".into())), Some("wg1".into()));
        assert_eq!(remember_choice(&mut stored, None), Some("wg1".into()), "a retry reuses it");
        assert_eq!(remember_choice(&mut stored, Some("new".into())), Some("new".into()));
        stored = None;
        assert_eq!(remember_choice(&mut stored, None), None, "an error or cancel clears it");
    }

    #[test]
    fn the_default_router_address_ignores_unusable_gateways() {
        assert_eq!(default_router_address(Some("192.168.8.1".into())), "192.168.8.1");
        assert_eq!(default_router_address(Some(" 10.0.0.1 ".into())), "10.0.0.1");
        for unusable in [None, Some(String::new()), Some("0.0.0.0".into()), Some("not an address".into()), Some("fe80::1".into())] {
            assert_eq!(default_router_address(unusable), "192.168.1.1");
        }
    }

    #[test]
    fn phone_lists_are_parsed_strictly_and_choices_validated() {
        let ok = format!("CELLBRIDGE-PHONES:{{\"phones\":{}}}\n", phones(&[phone("wg3", 2, false)]));
        assert_eq!(parse_phones(ok.as_bytes()).unwrap()[0].interface, "wg3");
        assert!(parse_phones(b"CELLBRIDGE-PHONES:{\"phones\":[]}\n").unwrap().is_empty());
        for bad in [
            "garbage".to_string(),
            format!("CELLBRIDGE-PHONES:{{\"phones\":{}}}", phones(&[phone("eth0", 1, false)])),
            format!("CELLBRIDGE-PHONES:{{\"phones\":{}}}", phones(&[phone("wg9", 1, false)])),
            format!("CELLBRIDGE-PHONES:{{\"phones\":{}}}", phones(&[phone("wg0", 0, false)])),
            format!("{ok}{ok}"),
        ] { assert!(parse_phones(bad.as_bytes()).is_err(), "{bad}"); }
        for good in ["new", "wg0", "wg7"] { assert!(valid_choice(good)); }
        for bad in ["", "wg8", "wg0; reboot", "NEW", "wg"] { assert!(!valid_choice(bad), "{bad}"); }
    }

    #[tokio::test]
    async fn unknown_host_key_never_sends_password() {
        let (state, auths, commands) = exercise_ssh(false, false).await;
        assert_eq!(state.state, "hostKey");
        assert!(state.fingerprint.unwrap().starts_with("SHA256:"));
        assert_eq!(auths, 0);
        assert!(commands.is_empty());
    }

    #[tokio::test]
    async fn real_ssh_uploads_scripts_streams_safe_logs_and_imports_result() {
        let (state, auths, commands) = exercise_ssh(true, false).await;
        assert_eq!(state.state, "success");
        assert_eq!(auths, 1);
        assert_eq!(commands.iter().filter(|c| c.contains("cat >")).count(), 4);
        assert!(commands.iter().any(|c| c.contains("register '") && c.ends_with(" 1")));
        assert_eq!(state.result.unwrap().phone_public_key, KEY);
        let logs = state.logs.into_iter().collect::<Vec<_>>().join("\n");
        assert!(logs.contains("Installing tools"));
        assert!(!logs.contains(PSK));
        assert!(!logs.contains("session-only-password"));
    }

    #[tokio::test]
    async fn offline_router_pauses_before_registration() {
        let (state, _, commands) = exercise_ssh(true, true).await;
        assert_eq!(state.state, "waitingForInternet");
        assert!(state.result.is_none());
        assert!(!commands.iter().any(|c| c.contains(" register ")));
    }

    /// Real-router interoperability check. Read-only: it authenticates and runs
    /// only inspection commands, never uploads or mutates. Credentials come
    /// from the environment and are never stored or printed.
    #[tokio::test]
    #[ignore = "manual; set CELLBRIDGE_TEST_ROUTER_HOST/USER/PASS"]
    async fn real_router_interop_read_only() {
        let Ok(endpoint) = std::env::var("CELLBRIDGE_TEST_ROUTER_HOST") else { return };
        let user = std::env::var("CELLBRIDGE_TEST_ROUTER_USER").expect("router user");
        let pass = std::env::var("CELLBRIDGE_TEST_ROUTER_PASS").expect("router password");
        let config = Arc::new(client::Config { inactivity_timeout: Some(Duration::from_secs(30)), ..Default::default() });

        let seen = Arc::new(Mutex::new(None));
        let _ = timeout(Duration::from_secs(20), client::connect_stream(
            config.clone(), tokio::net::TcpStream::connect(&endpoint).await.unwrap(),
            HostVerifier { expected: None, seen: seen.clone(), tunnel: Arc::default() })).await;
        let fingerprint = seen.lock().unwrap_or_else(|e| e.into_inner()).clone().expect("host key presented");
        println!("router fingerprint: {fingerprint}");

        let mut handle = timeout(Duration::from_secs(20), client::connect_stream(
            config, tokio::net::TcpStream::connect(&endpoint).await.unwrap(),
            HostVerifier { expected: Some(fingerprint), seen: Arc::new(Mutex::new(None)), tunnel: Arc::default() }))
            .await.expect("connect timeout").expect("connect with pinned key");
        let auth = handle.authenticate_password(user, pass).await.expect("auth");
        println!("auth result: {auth:?}");
        assert!(auth.success(), "password authentication accepted");
        let progress = Arc::new(Mutex::new(Snapshot::default()));
        for cmd in ["id -u", "command -v curl", "command -v wget", "sh -n /etc/init.d/dropbear || true"] {
            let result = command(&handle, cmd, None, &progress).await.expect("command");
            println!("$ {cmd} -> exit {} stdout {:?}", result.code, String::from_utf8_lossy(&result.stdout).trim());
        }
        let _ = handle.disconnect(russh::Disconnect::ByApplication, "", "").await;
    }

    /// Manual device fixture only: adb reverse tcp:22222 tcp:22222. It never
    /// executes scripts, and the fixed result key cannot match a real phone,
    /// so successful fixture commands cannot replace the phone configuration.
    #[tokio::test]
    #[ignore = "manual connected-device SSH fixture (five minute lifetime)"]
    async fn device_ssh_fixture() {
        // A stable host key makes the app's pinned fingerprint survive fixture
        // restarts. Kept outside the repo; never a real credential.
        let key_path = std::path::Path::new("/tmp/opencode/cellbridge-fixture-hostkey");
        let key = if let Ok(text) = std::fs::read_to_string(key_path) {
            russh::keys::PrivateKey::from_openssh(text.trim()).expect("fixture host key")
        } else {
            let generated = russh::keys::PrivateKey::random(&mut rand::rng(), russh::keys::Algorithm::Ed25519).unwrap();
            std::fs::write(key_path, generated.to_openssh(Default::default()).unwrap()).expect("save fixture host key");
            generated
        };
        let config = Arc::new(russh::server::Config { keys: vec![key], ..Default::default() });
        // Bind all interfaces so a phone on the same LAN can reach it at
        // <host-lan-ip>:22222 without adb reverse (which a Wi-Fi-bound socket
        // cannot use over loopback).
        let listener = tokio::net::TcpListener::bind("0.0.0.0:22222").await.unwrap();
        println!("Device fixture ready on 0.0.0.0:22222; root/session-only-password; offline until /tmp/opencode/cellbridge-fixture-online exists");
        let _ = timeout(Duration::from_secs(300), async {
            loop {
                let (socket, _) = listener.accept().await.unwrap();
                let handler = TestServer { calls: Arc::new(Mutex::new(Vec::new())), phones: "[]".into(), stale: "[]".into(), feeds: "[]".into(), tunnel_get: None,
                    forwards: Arc::default(), tunnel_replies: Arc::default(),
                    auths: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
                    offline: !std::path::Path::new("/tmp/opencode/cellbridge-fixture-online").exists(),
                    uploads: Default::default() };
                let config = config.clone();
                tokio::spawn(async move {
                    if let Ok(session) = russh::server::run_stream(config, socket, handler).await { let _ = session.await; }
                });
            }
        }).await;
    }
}
