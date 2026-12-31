//! Structured logging to a daily file in the data directory.
//! `UNDERTONE_LOG` overrides the filter, e.g. `UNDERTONE_LOG=undertone_lib=debug`.

use std::path::Path;
use tracing_appender::{non_blocking::WorkerGuard, rolling};
use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt, util::SubscriberInitExt};

/// The returned guard flushes pending lines when dropped, so keep it alive.
pub fn init(log_dir: &Path) -> Option<WorkerGuard> {
    let appender = rolling::Builder::new()
        .rotation(rolling::Rotation::DAILY)
        .filename_prefix("undertone")
        .filename_suffix("log")
        .max_log_files(5)
        .build(log_dir)
        .ok()?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let filter = EnvFilter::try_from_env("UNDERTONE_LOG")
        .unwrap_or_else(|_| EnvFilter::new("warn,undertone_lib=info"));

    let registry = tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_writer(writer).with_ansi(false));
    #[cfg(debug_assertions)]
    let registry = registry.with(fmt::layer().with_writer(std::io::stderr).compact());
    registry.try_init().ok()?;

    std::panic::set_hook(Box::new(|info| {
        tracing::error!(target: "undertone_lib::panic", "{info}");
    }));
    Some(guard)
}
