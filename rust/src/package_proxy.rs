//! Package proxy: lets a router with no internet fetch its opkg packages
//! through this device.
//!
//! The router's `uclient-fetch` sends `GET <full https URL>` to the proxy (it
//! does not use CONNECT) and expects the proxy to fetch that URL itself. This
//! module serves exactly one such request per connection and is deliberately
//! narrow: HTTPS `GET` only, for hosts the router's own package feeds name,
//! with size caps. `opkg` still verifies package signatures, so the proxy
//! needs no trust beyond that.

use std::{
    future::Future,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Largest request head accepted. Package URLs are short.
const MAX_HEAD: usize = 16 * 1024;
const MAX_PATH: usize = 2048;

#[derive(Debug, PartialEq, Eq)]
pub enum FetchError {
    /// The body is larger than the allowance.
    TooLarge,
    /// The upstream could not be reached or answered with an error.
    Failed,
}

/// Fetches one validated HTTPS URL. A trait so tests need no network.
pub trait Fetcher: Send + Sync {
    fn fetch(&self, url: &str, max_bytes: usize) -> impl Future<Output = Result<Vec<u8>, FetchError>> + Send;
}

pub struct PackageProxy {
    hosts: Vec<String>,
    per_request: usize,
    remaining: AtomicUsize,
    read_timeout: Duration,
}

impl PackageProxy {
    /// `hosts` are the only hosts that may be fetched. `per_request` caps one
    /// body; `total` caps everything this proxy relays.
    pub fn new(hosts: impl IntoIterator<Item = String>, per_request: usize, total: usize) -> Self {
        Self {
            hosts: hosts.into_iter().map(|h| h.to_ascii_lowercase()).collect(),
            per_request,
            remaining: AtomicUsize::new(total),
            read_timeout: Duration::from_secs(15),
        }
    }

    #[cfg(test)]
    fn with_read_timeout(mut self, timeout: Duration) -> Self { self.read_timeout = timeout; self }

    /// Serves one request on `stream`, then closes it.
    pub async fn serve<S, F>(&self, mut stream: S, fetcher: &F)
    where S: AsyncRead + AsyncWrite + Unpin, F: Fetcher {
        let (status, body) = match tokio::time::timeout(self.read_timeout, read_head(&mut stream)).await {
            Ok(Ok(head)) => self.answer(&head, fetcher).await,
            Ok(Err(status)) => (status, Vec::new()),
            Err(_) => (408, Vec::new()),
        };
        let reason = match status { 200 => "OK", 403 => "Forbidden", 405 => "Method Not Allowed", 408 => "Request Timeout",
            413 => "Payload Too Large", 431 => "Request Header Fields Too Large", _ => "Bad Gateway" };
        let head = format!("HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
        let _ = stream.write_all(head.as_bytes()).await;
        let _ = stream.write_all(&body).await;
        let _ = stream.shutdown().await;
    }

    async fn answer<F: Fetcher>(&self, head: &str, fetcher: &F) -> (u16, Vec<u8>) {
        let url = match self.validate(head) { Ok(url) => url, Err(status) => return (status, Vec::new()) };
        let allowance = self.per_request.min(self.remaining.load(Ordering::SeqCst));
        match fetcher.fetch(&url, allowance).await {
            Ok(body) if body.len() <= allowance => {
                // The total is only spent on bytes actually relayed.
                self.remaining.fetch_sub(body.len().min(self.remaining.load(Ordering::SeqCst)), Ordering::SeqCst);
                (200, body)
            }
            Ok(_) | Err(FetchError::TooLarge) => (413, Vec::new()),
            Err(FetchError::Failed) => (502, Vec::new()),
        }
    }

    /// Returns the normalised URL, or the status to refuse with.
    fn validate(&self, head: &str) -> Result<String, u16> {
        let line = head.lines().next().unwrap_or_default();
        let mut parts = line.split_ascii_whitespace();
        let (method, target, version) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        if method != "GET" { return Err(405); }
        if !matches!(version, "HTTP/1.0" | "HTTP/1.1") || parts.next().is_some() { return Err(403); }
        let rest = target.strip_prefix("https://").ok_or(403u16)?;
        let (authority, path) = match rest.find('/') { Some(i) => (&rest[..i], &rest[i..]), None => (rest, "/") };
        // No userinfo, and the default port only: `host`, never `host:port` tricks.
        let host = authority.strip_suffix(":443").unwrap_or(authority).to_ascii_lowercase();
        if host.is_empty() || host.contains(['@', ':', '[', ']']) || !self.hosts.contains(&host) { return Err(403); }
        if path.len() > MAX_PATH || path.chars().any(|c| c.is_control() || c == ' ' || c == '\\') || path.contains("..") {
            return Err(403);
        }
        Ok(format!("https://{host}{path}"))
    }
}

/// Reads up to the blank line that ends the request head.
async fn read_head<S: AsyncRead + Unpin>(stream: &mut S) -> Result<String, u16> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        let n = stream.read(&mut chunk).await.map_err(|_| 502u16)?;
        if n == 0 { return Err(502); }
        buffer.extend_from_slice(&chunk[..n]);
        if buffer.windows(4).any(|w| w == b"\r\n\r\n") { break; }
        if buffer.len() > MAX_HEAD { return Err(431); }
    }
    String::from_utf8(buffer).map_err(|_| 403)
}

/// Fetches over HTTPS with certificate verification against bundled roots.
pub struct HttpsFetcher {
    agent: ureq::Agent,
}

impl HttpsFetcher {
    pub fn new() -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(120)))
            .build()
            .into();
        Self { agent }
    }

    fn get(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, FetchError> {
        let mut current = url.to_string();
        for _ in 0..4 {
            let mut response = self.agent.get(&current).call().map_err(|_| FetchError::Failed)?;
            let status = response.status().as_u16();
            if matches!(status, 301 | 302 | 307 | 308) {
                // Follow a redirect only within the same host, over HTTPS.
                let next = response.headers().get("location").and_then(|v| v.to_str().ok()).unwrap_or_default();
                let host_of = |u: &str| u.strip_prefix("https://").and_then(|r| r.split(['/', ':']).next()).map(str::to_ascii_lowercase);
                let allowed = host_of(next).is_some() && host_of(next) == host_of(&current);
                if !allowed { return Err(FetchError::Failed); }
                current = next.to_string();
                continue;
            }
            if status != 200 { return Err(FetchError::Failed); }
            return match response.body_mut().with_config().limit(max_bytes as u64).read_to_vec() {
                Ok(body) => Ok(body),
                Err(ureq::Error::BodyExceedsLimit(_)) => Err(FetchError::TooLarge),
                Err(_) => Err(FetchError::Failed),
            };
        }
        Err(FetchError::Failed)
    }
}

impl Fetcher for HttpsFetcher {
    async fn fetch(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, FetchError> {
        let (agent, url) = (self.agent.clone(), url.to_string());
        tokio::task::spawn_blocking(move || HttpsFetcher { agent }.get(&url, max_bytes))
            .await.unwrap_or(Err(FetchError::Failed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Fake { urls: Mutex<Vec<String>>, reply: Result<Vec<u8>, FetchError> }
    impl Fake {
        fn ok(body: &[u8]) -> Self { Self { urls: Mutex::default(), reply: Ok(body.to_vec()) } }
        fn failing(error: FetchError) -> Self { Self { urls: Mutex::default(), reply: Err(error) } }
        fn fetched(&self) -> Vec<String> { self.urls.lock().unwrap().clone() }
    }
    impl Fetcher for Fake {
        async fn fetch(&self, url: &str, _max: usize) -> Result<Vec<u8>, FetchError> {
            self.urls.lock().unwrap().push(url.into());
            match &self.reply { Ok(body) => Ok(body.clone()), Err(FetchError::TooLarge) => Err(FetchError::TooLarge), Err(FetchError::Failed) => Err(FetchError::Failed) }
        }
    }

    fn proxy() -> PackageProxy { PackageProxy::new(["fw.gl-inet.com".to_string()], 1000, 1500) }

    /// Sends `raw` to a proxy and returns the status code and body it answers with.
    async fn ask(proxy: &PackageProxy, fetcher: &Fake, raw: &str) -> (u16, Vec<u8>) {
        let (mut client, server) = tokio::io::duplex(64 * 1024);
        client.write_all(raw.as_bytes()).await.unwrap();
        proxy.serve(server, fetcher).await;
        let mut reply = Vec::new();
        client.read_to_end(&mut reply).await.unwrap();
        let split = reply.windows(4).position(|w| w == b"\r\n\r\n").expect("response head") + 4;
        let head = String::from_utf8(reply[..split].to_vec()).unwrap();
        let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
        let length: usize = head.lines().find_map(|l| l.strip_prefix("Content-Length: ")).unwrap().trim().parse().unwrap();
        assert_eq!(reply.len() - split, length, "Content-Length matches the body");
        (status, reply[split..].to_vec())
    }

    fn get(target: &str) -> String { format!("GET {target} HTTP/1.1\r\nHost: x\r\nUser-Agent: wget\r\n\r\n") }

    #[tokio::test]
    async fn an_allowed_https_get_is_fetched_and_relayed() {
        let fake = Fake::ok(b"package bytes");
        let (status, body) = ask(&proxy(), &fake, &get("https://FW.gl-inet.com:443/releases/a.ipk")).await;
        assert_eq!((status, body.as_slice()), (200, &b"package bytes"[..]));
        assert_eq!(fake.fetched(), ["https://fw.gl-inet.com/releases/a.ipk"]);
    }

    #[tokio::test]
    async fn only_https_get_for_listed_hosts_is_served() {
        let cases = [
            ("POST https://fw.gl-inet.com/a HTTP/1.1\r\n\r\n".to_string(), 405),
            ("CONNECT fw.gl-inet.com:443 HTTP/1.1\r\n\r\n".to_string(), 405),
            (get("http://fw.gl-inet.com/a"), 403),
            (get("/a"), 403),
            (get("https://example.com/a"), 403),
            (get("https://fw.gl-inet.com.evil.example/a"), 403),
            (get("https://fw.gl-inet.com@evil.example/a"), 403),
            (get("https://evil.example@fw.gl-inet.com/a"), 403),
            (get("https://fw.gl-inet.com:8443/a"), 403),
            (get("https://fw.gl-inet.com/../etc/passwd"), 403),
            (get("https://fw.gl-inet.com/a b"), 403),
            ("GET https://fw.gl-inet.com/a HTTP/2\r\n\r\n".to_string(), 403),
        ];
        for (raw, expected) in cases {
            let fake = Fake::ok(b"x");
            let (status, _) = ask(&proxy(), &fake, &raw).await;
            assert_eq!(status, expected, "{raw}");
            assert!(fake.fetched().is_empty(), "nothing is fetched for {raw}");
        }
    }

    #[tokio::test]
    async fn oversized_and_failed_fetches_are_reported_without_a_body() {
        let (status, body) = ask(&proxy(), &Fake::ok(&[0u8; 1001]), &get("https://fw.gl-inet.com/a")).await;
        assert_eq!((status, body.len()), (413, 0));
        let (status, _) = ask(&proxy(), &Fake::failing(FetchError::TooLarge), &get("https://fw.gl-inet.com/a")).await;
        assert_eq!(status, 413);
        let (status, _) = ask(&proxy(), &Fake::failing(FetchError::Failed), &get("https://fw.gl-inet.com/a")).await;
        assert_eq!(status, 502);
    }

    #[tokio::test]
    async fn the_total_allowance_is_spent_only_on_relayed_bytes() {
        let proxy = proxy(); // 1000 per request, 1500 in total
        let fake = Fake::ok(&[1u8; 900]);
        assert_eq!(ask(&proxy, &fake, &get("https://fw.gl-inet.com/a")).await.0, 200);
        assert_eq!(ask(&proxy, &fake, &get("https://fw.gl-inet.com/b")).await.0, 413, "600 left, 900 does not fit");
        assert_eq!(ask(&proxy, &Fake::ok(&[1u8; 500]), &get("https://fw.gl-inet.com/c")).await.0, 200, "a failed one costs nothing");
        assert_eq!(ask(&proxy, &Fake::ok(&[1u8; 200]), &get("https://fw.gl-inet.com/d")).await.0, 413, "100 left");
    }

    #[tokio::test]
    async fn an_oversized_or_unfinished_request_head_is_refused_cleanly() {
        let fake = Fake::ok(b"x");
        let (status, _) = ask(&proxy(), &fake, &format!("GET /{}", "a".repeat(20_000))).await;
        assert_eq!(status, 431);
        // Never finishes its head: the proxy gives up rather than waiting forever.
        let slow = proxy().with_read_timeout(Duration::from_millis(50));
        let (mut client, server) = tokio::io::duplex(1024);
        client.write_all(b"GET https://fw.gl-inet.com/a HTTP/1.1\r\n").await.unwrap();
        slow.serve(server, &fake).await;
        let mut reply = String::new();
        client.read_to_string(&mut reply).await.unwrap();
        assert!(reply.starts_with("HTTP/1.1 408"), "{reply}");
        assert!(fake.fetched().is_empty());
    }

    /// Manual: needs internet. Fetches the real GL.iNet package index.
    #[tokio::test]
    #[ignore = "manual; needs internet"]
    async fn real_fetch_of_the_package_index() {
        let fetcher = HttpsFetcher::new();
        let url = "https://fw.gl-inet.com/releases/qsdk_v12.5/packages-4.x/ipq53xx/be9300/packages/Packages.gz";
        let body = fetcher.fetch(url, 5_000_000).await.expect("fetch");
        assert!(body.len() > 100_000 && body.starts_with(&[0x1f, 0x8b]), "{} bytes", body.len());
        assert_eq!(fetcher.fetch(url, 1000).await, Err(FetchError::TooLarge));
    }
}
