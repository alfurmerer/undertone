//! Where audio bytes come from.

use crate::error::Result;
use std::path::PathBuf;
use std::sync::Arc;
use symphonia::core::io::MediaSource;

#[derive(Debug, Clone, PartialEq)]
pub enum Locator {
    File(PathBuf),
    /// A finite file on a server.
    Http { url: String, headers: Vec<(String, String)> },
    /// A finished recording delivered in HLS segments.
    Hls { url: String, headers: Vec<(String, String)> },
    /// An endless stream, such as a radio station.
    Live { url: String },
    /// A stream in the user's own network, at an address they typed. No other
    /// kind is ever opened there.
    Own { url: String, live: bool },
}

/// Unblocks a pending read so a voice can be dropped without waiting for the
/// network.
pub type Cancel = Arc<dyn Fn() + Send + Sync>;

pub struct OpenSource {
    pub media: Box<dyn MediaSource>,
    /// File extension or container name, to help format detection.
    pub hint: Option<String>,
    pub cancel: Cancel,
}

/// Turns a locator into readable bytes. Called on a voice's own thread, so
/// implementations may block.
pub trait SourceOpener: Send + Sync {
    fn open(&self, locator: &Locator) -> Result<OpenSource>;
}
