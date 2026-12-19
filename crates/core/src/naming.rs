use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};

/// 成片文件名：RecFrame QY_YYYYMMDD_HHMMSS.mp4
pub fn file_name(local: DateTime<Local>) -> String {
    format!("RecFrame QY_{}.mp4", local.format("%Y%m%d_%H%M%S"))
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

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn recording_name_has_brand_prefix_and_compact_time() {
        let t = Local.with_ymd_and_hms(2026, 12, 19, 15, 4, 5).unwrap();
        assert_eq!(file_name(t), "RecFrame QY_20261219_150405.mp4");
    }
}
