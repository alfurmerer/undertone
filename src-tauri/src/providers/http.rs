//! Helpers the web providers share.

use crate::error::{Error, Result};
use crate::net::{Net, read_limited};
use crate::system::secrets;
use reqwest::{RequestBuilder, StatusCode, header};
use serde::de::DeserializeOwned;
use std::sync::Arc;
use std::time::Duration;

/// Far above any real answer; the longest are a few megabytes.
const MAX_ANSWER: usize = 32 * 1024 * 1024;

#[derive(Clone)]
pub struct Api {
    pub net: Arc<Net>,
    pub name: &'static str,
}

impl Api {
    pub async fn json<T: DeserializeOwned>(&self, url: &str, query: &[(&str, &str)]) -> Result<T> {
        self.send(self.net.get(url)?.query(query)).await
    }

    pub async fn send<T: DeserializeOwned>(&self, request: RequestBuilder) -> Result<T> {
        let request = request.timeout(Duration::from_secs(20));
        let again = request.try_clone();
        let mut response = request.send().await?;
        // A short "slow down" or a hiccup is worth waiting out once; a long
        // wait is not.
        if (response.status() == StatusCode::TOO_MANY_REQUESTS || response.status().is_server_error())
            && let Some(again) = again
        {
            let wait = response
                .headers()
                .get(header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
                .unwrap_or(2);
            if wait <= 5 {
                tokio::time::sleep(Duration::from_secs(wait.max(1))).await;
                response = again.send().await?;
            }
        }
        match response.status() {
            s if s.is_success() => {}
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                return Err(Error::provider(
                    self.name,
                    "access was refused. Check the credentials in Settings, under Sources",
                ));
            }
            StatusCode::TOO_MANY_REQUESTS => {
                return Err(Error::provider(self.name, "too many requests. Try again in a few minutes"));
            }
            s if s.is_server_error() => {
                return Err(Error::Network(format!("{} is having trouble right now ({s})", self.name)));
            }
            s => return Err(Error::provider(self.name, format!("the server answered {s}"))),
        }
        let bytes = read_limited(response, MAX_ANSWER).await?;
        serde_json::from_slice(&bytes).map_err(|e| {
            tracing::warn!("{}: unexpected answer: {e}", self.name);
            Error::provider(self.name, "the answer could not be understood")
        })
    }

    /// Reads a credential the user saved in Settings.
    pub fn credential(&self, provider: &str, field: &str) -> Result<String> {
        secrets::get(provider, field).ok_or_else(|| Error::CredentialsRequired(self.name.into()))
    }
}

/// Fields that may be missing, `null`, a string or a number.
pub fn text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.trim().to_owned(),
        serde_json::Value::Number(n) => n.to_string(),
        // The Internet Archive repeats fields as lists.
        serde_json::Value::Array(a) => a.first().map(text).unwrap_or_default(),
        _ => String::new(),
    }
}

/// An id from a source, made safe to use as one part of an address. Ids are
/// kept in the library and could have come from anywhere.
pub fn part(id: &str) -> String {
    let mut out = String::with_capacity(id.len());
    for b in id.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out += &format!("%{b:02X}"),
        }
    }
    // These would mean a folder rather than a name.
    if matches!(out.as_str(), "." | "..") { "_".into() } else { out }
}

pub fn year(date: &str) -> Option<i32> {
    date.get(..4)?.parse().ok().filter(|y| *y > 1000)
}

pub fn some(s: String) -> Option<String> {
    (!s.is_empty()).then_some(s)
}
