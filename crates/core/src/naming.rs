use std::path::{Path, PathBuf};

use crate::time::LocalTime;

/// 成片文件名：RECFrame QY_YYYYMMDD_HHMMSS.mp4
pub fn file_name(local: &LocalTime) -> String {
    format!("RECFrame QY_{}.mp4", local.compact())
}

/// 目录里已有同名文件时依次加 _1、_2……，保证不覆盖旧录像。
pub fn unique_path(dir: &Path, local: &LocalTime) -> PathBuf {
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

    #[test]
    fn recording_name_has_brand_prefix_and_compact_time() {
        let t = LocalTime {
            year: 2026,
            month: 12,
            day: 19,
            hour: 15,
            minute: 4,
            second: 5,
            millisecond: 0,
        };
        assert_eq!(file_name(&t), "RECFrame QY_20261219_150405.mp4");
    }
}
