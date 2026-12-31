//! Watches library folders and asks for a rescan once changes settle.
//! Relies on change notifications from Windows, so it costs nothing at rest.

use crate::error::{Error, Result};
use crate::system::filesystem::is_audio_file;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

/// How long a folder must stay quiet first, so a copy in progress is not
/// scanned file by file.
const QUIET: Duration = Duration::from_secs(3);

/// Stops watching when dropped.
pub struct LibraryWatcher {
    _watcher: RecommendedWatcher,
}

impl LibraryWatcher {
    pub fn start(dirs: &[PathBuf], on_change: impl Fn() + Send + 'static) -> Result<Self> {
        let failed = |e: notify::Error| Error::Internal(format!("could not watch folders: {e}"));
        let (tx, rx) = mpsc::channel::<()>();
        let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let Ok(event) = event else { return };
            let relevant = match event.kind {
                EventKind::Access(_) => false,
                // A removed or renamed folder has no extension left to check.
                EventKind::Remove(_) => true,
                _ => event.paths.iter().any(|p| is_audio_file(p) || p.is_dir()),
            };
            if relevant {
                let _ = tx.send(());
            }
        })
        .map_err(failed)?;
        for dir in dirs.iter().filter(|d| d.is_dir()) {
            watcher.watch(dir, RecursiveMode::Recursive).map_err(failed)?;
        }

        std::thread::Builder::new().name("library-watch".into()).spawn(move || {
            // Dropping the watcher closes the channel and ends this thread.
            while rx.recv().is_ok() {
                while rx.recv_timeout(QUIET).is_ok() {}
                on_change();
            }
        })?;
        Ok(Self { _watcher: watcher })
    }
}
