use std::path::Path;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::EnvFilter;

use crate::error::{AppError, Result};

/// Dönen değer yaşadığı sürece günlük arka planda diske yazılır.
pub struct LogGuard {
    _guard: WorkerGuard,
}

pub fn init(directory: &Path) -> Result<LogGuard> {
    std::fs::create_dir_all(directory)?;
    let appender = Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("ytm")
        .filename_suffix("log")
        .max_log_files(7)
        .build(directory)
        .map_err(|error| AppError::Io(std::io::Error::other(error)))?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let filter = EnvFilter::try_from_env("YTM_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    if let Err(error) =
        tracing_subscriber::fmt().with_env_filter(filter).with_ansi(false).with_writer(writer).try_init()
    {
        eprintln!("Günlük başlatılamadı: {error}");
    }
    Ok(LogGuard { _guard: guard })
}
