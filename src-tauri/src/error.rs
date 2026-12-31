//! One error type for the whole backend.
//!
//! Commands return `Result<T>`; the error is serialised to the UI as
//! `{ kind, message }` so the frontend can react to the category and still
//! show a readable sentence.

use serde::{Serialize, Serializer, ser::SerializeStruct};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("File error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Network error: {0}")]
    Network(String),
    #[error("{provider}: {message}")]
    Provider { provider: String, message: String },
    #[error("{0} needs credentials. Add them in Settings, under Sources.")]
    CredentialsRequired(String),
    #[error("Audio error: {0}")]
    Audio(String),
    #[error("Could not read tags: {0}")]
    Tags(String),
    #[error("{0}")]
    NotAllowed(String),
    #[error("{0} was not found")]
    NotFound(String),
    #[error("{0}")]
    Invalid(String),
    #[error("Internal error: {0}")]
    Internal(String),
}

impl Error {
    pub fn kind(&self) -> &'static str {
        match self {
            Error::Database(_) => "database",
            Error::Io(_) => "io",
            Error::Network(_) => "network",
            Error::Provider { .. } => "provider",
            Error::CredentialsRequired(_) => "credentials",
            Error::Audio(_) => "audio",
            Error::Tags(_) => "tags",
            Error::NotAllowed(_) => "not_allowed",
            Error::NotFound(_) => "not_found",
            Error::Invalid(_) => "invalid",
            Error::Internal(_) => "internal",
        }
    }

    pub fn provider(provider: &str, message: impl Into<String>) -> Self {
        Error::Provider { provider: provider.to_owned(), message: message.into() }
    }

    /// Whether trying the same thing again has a reasonable chance of working.
    pub fn is_transient(&self) -> bool {
        matches!(self, Error::Network(_))
    }
}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        if crate::net::was_refused(&e) {
            return crate::net::refused();
        }
        // The URL may hold an API key, so it is dropped before the message is kept.
        let e = e.without_url();
        let message = if e.is_timeout() {
            "the server took too long to answer".to_owned()
        } else if e.is_connect() {
            "could not connect. Check your internet connection".to_owned()
        } else if let Some(status) = e.status() {
            format!("the server answered {status}")
        } else {
            e.to_string()
        };
        Error::Network(message)
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Internal(format!("unexpected data: {e}"))
    }
}

impl From<tauri::Error> for Error {
    fn from(e: tauri::Error) -> Self {
        Error::Internal(e.to_string())
    }
}

impl From<tokio::task::JoinError> for Error {
    fn from(e: tokio::task::JoinError) -> Self {
        Error::Internal(e.to_string())
    }
}

impl Serialize for Error {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut s = serializer.serialize_struct("Error", 2)?;
        s.serialize_field("kind", self.kind())?;
        s.serialize_field("message", &self.to_string())?;
        s.end()
    }
}

/// Runs blocking work (SQLite, tag parsing, disk) off the async runtime.
pub async fn blocking<T, F>(f: F) -> Result<T>
where
    F: FnOnce() -> Result<T> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(f).await?
}
