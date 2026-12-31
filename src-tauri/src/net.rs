//! The one place network requests start from, so that local-only mode can
//! switch all of them off, and so that no answer can be larger than expected.
//!
//! Nothing leads into the user's own network: addresses that name a device
//! there are refused, and so are names that turn out to belong to one. That is
//! decided where names are looked up, so the address that was checked is the
//! one connected to, also after a redirect. Only a stream the user typed may be
//! at home, and it has to be asked for with [`Reach::OwnNetwork`].

use crate::error::{Error, Result};
use futures_util::StreamExt;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::{Client, RequestBuilder, Response, redirect};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use url::{Host, Url};

pub const USER_AGENT: &str = concat!("Undertone/", env!("CARGO_PKG_VERSION"), " (desktop music player)");

/// Where a request may go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Internet,
    /// Also to devices in the user's own network, for addresses they typed.
    OwnNetwork,
}

#[derive(Default)]
pub struct Net {
    /// Created on first use: setting up TLS would slow down startup.
    client: OnceLock<Client>,
    /// For addresses in the user's own network, which few people need.
    own_client: OnceLock<Client>,
    local_only: AtomicBool,
    /// For tests, whose servers run on this computer.
    allow_local: AtomicBool,
}

impl Net {
    pub fn set_local_only(&self, on: bool) {
        self.local_only.store(on, Ordering::Relaxed);
    }

    pub fn is_local_only(&self) -> bool {
        self.local_only.load(Ordering::Relaxed)
    }

    /// Refuses in local-only mode.
    pub fn check_online(&self) -> Result<()> {
        if self.is_local_only() {
            return Err(Error::NotAllowed(
                "Local-only mode is on, so Undertone is not using the internet. You can turn it off in Settings, under Privacy.".into(),
            ));
        }
        Ok(())
    }

    fn client(&self, reach: Reach) -> Result<&Client> {
        self.check_online()?;
        let reach = if self.allow_local.load(Ordering::Relaxed) { Reach::OwnNetwork } else { reach };
        let (slot, builder) = match reach {
            Reach::Internet => (&self.client, builder().dns_resolver(Arc::new(PublicOnly::new()))),
            Reach::OwnNetwork => (&self.own_client, builder()),
        };
        if let Some(client) = slot.get() {
            return Ok(client);
        }
        let client = builder
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(10))
            // Limits silence between reads, not the length of a download.
            .read_timeout(Duration::from_secs(20))
            .redirect(redirect::Policy::custom(move |attempt| follow(attempt, reach)))
            .pool_max_idle_per_host(2)
            .pool_idle_timeout(Duration::from_secs(30))
            .build()?;
        Ok(slot.get_or_init(|| client))
    }

    /// Asks a server on the internet.
    pub fn get(&self, url: &str) -> Result<RequestBuilder> {
        self.get_within(Reach::Internet, url)
    }

    pub fn get_within(&self, reach: Reach, url: &str) -> Result<RequestBuilder> {
        if reach == Reach::Internet {
            self.check_public(url)?;
        }
        Ok(self.client(reach)?.get(url))
    }

    /// How far an address the user typed has to reach.
    pub async fn reach_of(&self, url: &Url) -> Result<Reach> {
        self.check_online()?;
        if is_local(url) {
            return Ok(Reach::OwnNetwork);
        }
        let host = url.host_str().unwrap_or_default();
        // A name nobody knows is reported when it is opened.
        let found: Vec<_> = tokio::net::lookup_host((host, 0)).await.map(Iterator::collect).unwrap_or_default();
        let at_home = !found.is_empty() && found.iter().all(|a| is_local_ip(a.ip()));
        Ok(if at_home { Reach::OwnNetwork } else { Reach::Internet })
    }

    /// Refuses addresses that are plainly not on the public web.
    fn check_public(&self, url: &str) -> Result<()> {
        let public = Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && !is_local(&u));
        if public || self.allow_local.load(Ordering::Relaxed) {
            return Ok(());
        }
        Err(refused())
    }

    #[doc(hidden)]
    pub fn allow_local_addresses(&self) {
        self.allow_local.store(true, Ordering::Relaxed);
    }

    pub fn post(&self, url: &str) -> Result<RequestBuilder> {
        self.check_public(url)?;
        Ok(self.client(Reach::Internet)?.post(url))
    }
}

pub fn refused() -> Error {
    Error::NotAllowed(NotPublic.to_string())
}

/// Why a connection was not made. Travels inside the client's own error.
#[derive(Debug, thiserror::Error)]
#[error("This address leads into your own network, so it was not opened. If it is a stream of yours, add it again with \"Add a stream\".")]
struct NotPublic;

/// Whether a request failed because it led into the local network.
pub fn was_refused(e: &reqwest::Error) -> bool {
    let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(e);
    while let Some(e) = cause {
        if e.is::<NotPublic>() {
            return true;
        }
        cause = e.source();
    }
    false
}

/// Looks names up, and leaves out every address in the local network.
struct PublicOnly {
    /// A company's proxy is often a machine in its own network.
    proxies: Vec<String>,
}

impl PublicOnly {
    fn new() -> Self {
        let proxies = ["http_proxy", "https_proxy", "all_proxy", "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"]
            .iter()
            .filter_map(|name| std::env::var(name).ok())
            .filter_map(|proxy| proxy_host(&proxy))
            .collect();
        Self { proxies }
    }
}

fn proxy_host(proxy: &str) -> Option<String> {
    let url = if proxy.contains("://") { Url::parse(proxy) } else { Url::parse(&format!("http://{proxy}")) };
    Some(url.ok()?.host_str()?.to_ascii_lowercase())
}

impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        let is_proxy = self.proxies.iter().any(|p| p.eq_ignore_ascii_case(name.as_str()));
        Box::pin(async move {
            let found: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            let public: Vec<_> = found.iter().copied().filter(|a| is_proxy || !is_local_ip(a.ip())).collect();
            if public.is_empty() && !found.is_empty() {
                return Err(NotPublic.into());
            }
            Ok(Box::new(public.into_iter()) as Addrs)
        })
    }
}

#[cfg(not(target_os = "android"))]
fn builder() -> reqwest::ClientBuilder {
    Client::builder()
}

/// Android's own encryption is out of reach here, so the app brings its own,
/// with the list of certificate authorities that Firefox trusts.
#[cfg(target_os = "android")]
fn builder() -> reqwest::ClientBuilder {
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    // Deprecated only for lacking post-quantum key exchange; its successor
    // needs a C and assembler toolchain for every phone processor.
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let mut tls = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .expect("the provider supports TLS 1.2 and 1.3")
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Client::builder().tls_backend_preconfigured(tls)
}

const MAX_REDIRECTS: usize = 8;

fn follow(attempt: redirect::Attempt, reach: Reach) -> redirect::Action {
    if attempt.previous().len() > MAX_REDIRECTS {
        return attempt.error("too many redirects");
    }
    // Names are looked at again when they are resolved; bare numbers never are.
    if reach == Reach::Internet && is_local(attempt.url()) {
        return attempt.error(NotPublic);
    }
    attempt.follow()
}

/// Whether an address belongs to this computer or its network.
fn is_local_ip(ip: IpAddr) -> bool {
    fn v4(ip: Ipv4Addr) -> bool {
        let [a, b, ..] = ip.octets();
        ip.is_private()
            || ip.is_loopback()
            || ip.is_link_local()
            || ip.is_unspecified()
            || ip.is_broadcast()
            || ip.is_multicast()
            || a == 0
            || (a == 100 && (64..128).contains(&b))
    }
    /// The old address that some networks wrap in a new one.
    fn wrapped(ip: Ipv6Addr) -> Option<Ipv4Addr> {
        let of = |high: u16, low: u16| Ipv4Addr::from((u32::from(high) << 16) | u32::from(low));
        match ip.segments() {
            [0x64, 0xff9b, 0, 0, 0, 0, high, low] | [0, 0, 0, 0, 0, 0, high, low] => Some(of(high, low)),
            [0x2002, high, low, ..] => Some(of(high, low)),
            _ => None,
        }
    }
    match ip.to_canonical() {
        IpAddr::V4(ip) => v4(ip),
        IpAddr::V6(ip) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_multicast()
                || ip.is_unique_local()
                || ip.is_unicast_link_local()
                || wrapped(ip).is_some_and(v4)
        }
    }
}

/// Whether an address names this computer or its network rather than the web.
fn is_local(url: &Url) -> bool {
    match url.host() {
        None => true,
        Some(Host::Ipv4(ip)) => is_local_ip(ip.into()),
        Some(Host::Ipv6(ip)) => is_local_ip(ip.into()),
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            // A name without a dot is a device in the local network.
            !name.contains('.')
                || [".localhost", ".local", ".lan", ".internal", ".home.arpa"].iter().any(|end| name.ends_with(end))
        }
    }
}

/// Reads an answer into memory, giving up once it is larger than `max` bytes.
/// The length a server claims is only a hint, so the bytes are counted too.
pub async fn read_limited(response: Response, max: usize) -> Result<Vec<u8>> {
    let too_large = || Error::Invalid(format!("the server sent more than {} MB", max.div_ceil(1024 * 1024)));
    let claimed = response.content_length().unwrap_or(0);
    if claimed > max as u64 {
        return Err(too_large());
    }
    let mut out = Vec::with_capacity(claimed as usize);
    let mut stream = response.bytes_stream();
    while let Some(bytes) = stream.next().await {
        let bytes = bytes?;
        if out.len() + bytes.len() > max {
            return Err(too_large());
        }
        out.extend_from_slice(&bytes);
    }
    Ok(out)
}

/// The start of a partial answer: 5 for "bytes 5-9/10".
pub fn content_start(response: &Response) -> Option<u64> {
    let range = response.headers().get(reqwest::header::CONTENT_RANGE)?.to_str().ok()?;
    range.strip_prefix("bytes ")?.split('-').next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_in_the_local_network_are_recognised() {
        let local = |s: &str| is_local(&Url::parse(s).unwrap());
        for url in [
            "http://localhost/x", "http://127.0.0.1:8080/", "http://2130706433/", "http://0x7f.1/", "http://192.168.1.1/",
            "http://10.0.0.4/", "http://172.16.0.1/", "http://169.254.169.254/latest", "http://100.64.0.1/", "http://[::1]/",
            "http://[::ffff:192.168.0.1]/", "http://[fd00::1]/", "http://[fe80::1]/", "http://nas/", "http://nas.local./",
            "http://router.LAN/", "http://0.0.0.0/", "http://[64:ff9b::192.168.0.1]/", "http://[2002:7f00:1::]/", "http://[::127.0.0.1]/",
        ] {
            assert!(local(url), "{url}");
        }
        for url in ["https://archive.org/x", "http://8.8.8.8/", "https://[2606:4700::1111]/", "http://100.128.0.1/", "https://a.localhost.example.com/"] {
            assert!(!local(url), "{url}");
        }
    }

    #[test]
    fn only_web_addresses_are_public() {
        let net = Net::default();
        assert!(net.check_public("https://example.com/feed").is_ok());
        for url in ["file:///C:/x", "\\\\server\\share", "http://192.168.0.1/", "ftp://example.com/"] {
            assert!(net.check_public(url).is_err(), "{url}");
            assert!(net.get(url).is_err(), "{url}");
        }
    }

    /// The name of this computer looks nothing like a local address, but leads
    /// to one. Names on the web can be made to do the same.
    #[tokio::test]
    async fn names_that_lead_into_the_local_network_are_refused() {
        let resolve = |name: &str| PublicOnly { proxies: vec!["LocalHost".into()] }.resolve(name.parse().unwrap());
        let strict = |name: &str| PublicOnly { proxies: Vec::new() }.resolve(name.parse().unwrap());
        assert!(strict("localhost").await.is_err_and(|e| e.is::<NotPublic>()));
        assert!(resolve("localhost").await.is_ok(), "a proxy may be at home");

        // The reason has to survive the client's own wrapping.
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = builder().dns_resolver(Arc::new(PublicOnly { proxies: Vec::new() })).build().unwrap();
        let error = client.get(format!("http://localhost:{}/", server.local_addr().unwrap().port())).send().await.unwrap_err();
        assert!(was_refused(&error), "{error:?}");
        assert!(matches!(Error::from(error), Error::NotAllowed(_)));
        server.set_nonblocking(true).unwrap();
        assert!(server.accept().is_err(), "nothing may reach the server");
    }

    /// A server on the web that answers with an address at home.
    #[tokio::test]
    async fn redirects_into_the_local_network_are_refused() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let _ = stream.read(&mut [0; 2048]);
            let _ = write!(stream, "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{port}/admin\r\nContent-Length: 0\r\n\r\n");
        });
        // The first name stands for a public one: a proxy is let through.
        let client = builder()
            .dns_resolver(Arc::new(PublicOnly { proxies: vec!["localhost".into()] }))
            .redirect(redirect::Policy::custom(|a| follow(a, Reach::Internet)))
            .build()
            .unwrap();
        let error = client.get(format!("http://localhost:{port}/")).send().await.unwrap_err();
        assert!(was_refused(&error), "{error:?}");
    }

    #[tokio::test]
    async fn a_typed_address_at_home_is_recognised() {
        let net = Net::default();
        let reach = async |s: &str| net.reach_of(&Url::parse(s).unwrap()).await.unwrap();
        assert_eq!(reach("http://192.168.1.20:8000/radio").await, Reach::OwnNetwork);
        assert_eq!(reach("http://localhost/").await, Reach::OwnNetwork);
        assert_eq!(reach("http://8.8.8.8/").await, Reach::Internet);
        net.set_local_only(true);
        assert!(net.reach_of(&Url::parse("http://nas/").unwrap()).await.is_err());
    }

    #[test]
    fn a_proxy_is_known_by_its_name() {
        assert_eq!(proxy_host("http://user:pw@Proxy.corp:3128").as_deref(), Some("proxy.corp"));
        assert_eq!(proxy_host("proxy:8080").as_deref(), Some("proxy"));
    }
}
