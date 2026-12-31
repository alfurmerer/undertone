//! The one place network requests start from, so that local-only mode can
//! switch all of them off, and so that no answer can be larger than expected.
//!
//! Addresses found in feeds and search results are not trusted to stay on the
//! internet: one that names a device in the user's own network is refused.
//! Only stream addresses the user typed may point there.

use crate::error::{Error, Result};
use futures_util::StreamExt;
use reqwest::{Client, RequestBuilder, Response, redirect};
use std::net::{IpAddr, Ipv4Addr};
#[cfg(target_os = "android")]
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use url::{Host, Url};

pub const USER_AGENT: &str = concat!("Undertone/", env!("CARGO_PKG_VERSION"), " (desktop music player)");

#[derive(Default)]
pub struct Net {
    /// Created on first use: setting up TLS would slow down startup.
    client: OnceLock<Client>,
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

    fn client(&self) -> Result<&Client> {
        self.check_online()?;
        if let Some(client) = self.client.get() {
            return Ok(client);
        }
        let client = builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(10))
            // Limits silence between reads, not the length of a download.
            .read_timeout(Duration::from_secs(20))
            .redirect(redirect::Policy::custom(follow))
            .pool_max_idle_per_host(2)
            .pool_idle_timeout(Duration::from_secs(30))
            .build()?;
        Ok(self.client.get_or_init(|| client))
    }

    pub fn get(&self, url: &str) -> Result<RequestBuilder> {
        Ok(self.client()?.get(url))
    }

    /// Like [`Net::get`], for an address that came from someone else.
    pub fn get_public(&self, url: &str) -> Result<RequestBuilder> {
        self.check_public(url)?;
        self.get(url)
    }

    /// Refuses addresses that are not on the public web.
    pub fn check_public(&self, url: &str) -> Result<()> {
        let public = Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && !is_local(&u));
        if public || self.allow_local.load(Ordering::Relaxed) {
            return Ok(());
        }
        Err(Error::NotAllowed("The source gave an address that is not on the public internet, so it was not opened.".into()))
    }

    #[doc(hidden)]
    pub fn allow_local_addresses(&self) {
        self.allow_local.store(true, Ordering::Relaxed);
    }

    pub fn post(&self, url: &str) -> Result<RequestBuilder> {
        Ok(self.client()?.post(url))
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

fn follow(attempt: redirect::Attempt) -> redirect::Action {
    if attempt.previous().len() > MAX_REDIRECTS {
        return attempt.error("too many redirects");
    }
    let from_public = attempt.previous().first().is_some_and(|u| !is_local(u));
    if from_public && is_local(attempt.url()) {
        return attempt.error("the server pointed into the local network");
    }
    attempt.follow()
}

/// Whether an address names this computer or its network rather than the web.
fn is_local(url: &Url) -> bool {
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
    match url.host() {
        None => true,
        Some(Host::Ipv4(ip)) => v4(ip),
        Some(Host::Ipv6(ip)) => match ip.to_canonical() {
            IpAddr::V4(ip) => v4(ip),
            IpAddr::V6(ip) => {
                ip.is_loopback()
                    || ip.is_unspecified()
                    || ip.is_multicast()
                    || ip.is_unique_local()
                    || ip.is_unicast_link_local()
            }
        },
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
            "http://router.LAN/", "http://0.0.0.0/",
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
        }
    }
}
