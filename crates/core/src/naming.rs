use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};

/// 成片文件名：record_YYYYMMDD_HHMMSS.mp4
pub fn file_name(local: DateTime<Local>) -> String {
    format!("record_{}.mp4", local.format("%Y%m%d_%H%M%S"))
}

/// 目录里已有同名文件时依次加 _1、_2……，保证不覆盖旧录像。
pub fn unique_path(dir: &Path, local: DateTime<Local>) -> PathBuf {
    let base = file_name(local);
    let stem = base.strip_suffix(".mp4").unwrap_or(&base);
    let mut path = dir.join(&base);
    let mut n = 1u32;
    while path.exists() {
        path = dir.join(format!("{stem}_{n}.mp4"));
        n += 1;
    }
    path
}