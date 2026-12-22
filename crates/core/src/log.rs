use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::time::now;

const MAX_BYTES: u64 = 4 * 1024 * 1024;
const LOG_PREFIX: &str = "RECFrame QY_";

struct Sink {
    file: Option<File>,
    stderr: bool,
}

static SINK: OnceLock<Mutex<Sink>> = OnceLock::new();

/// 当天日志文件：%LOCALAPPDATA%\RECFrame\logs\RECFrame QY_YYYY-MM-DD.log
pub fn default_path() -> PathBuf {
    let base = std::env::var_os("RECFRAME_SETTINGS_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir);
    let name = format!("{LOG_PREFIX}{}.log", now().date_iso());
    base.join("logs").join(name)
}

/// 打开日志文件并追加写入。单文件超过 4 MB 时改名为 .1 再续写。
pub fn init(path: &Path, stderr: bool) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    rotate_if_needed(path);
    let file = OpenOptions::new().create(true).append(true).open(path)?;
    let _ = SINK.set(Mutex::new(Sink {
        file: Some(file),
        stderr,
    }));
    Ok(())
}

fn rotate_if_needed(path: &Path) {
    let Ok(meta) = fs::metadata(path) else { return };
    if meta.len() < MAX_BYTES {
        return;
    }
    let mut backup = path.as_os_str().to_owned();
    backup.push(".1");
    let _ = fs::rename(path, PathBuf::from(backup));
}

pub fn info(message: impl AsRef<str>) {
    write_line("INFO", message.as_ref());
}

pub fn warn(message: impl AsRef<str>) {
    write_line("WARN", message.as_ref());
}

pub fn error(message: impl AsRef<str>) {
    write_line("ERROR", message.as_ref());
}

fn write_line(level: &str, message: &str) {
    let line = format!(
        "{} [{}] {}\n",
        now().log_timestamp(),
        level,
        message
    );
    let Some(sink) = SINK.get() else { return };
    let Ok(mut sink) = sink.lock() else { return };
    if let Some(file) = sink.file.as_mut() {
        let _ = file.write_all(line.as_bytes());
        let _ = file.flush();
    }
    if sink.stderr {
        let _ = std::io::stderr().write_all(line.as_bytes());
    }
}
