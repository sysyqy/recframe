//! 轻量时间戳。核心层默认用 `SystemTime` 的 UTC 日历；平台可注入本地时间提供方。
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LocalTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub millisecond: u16,
}

impl LocalTime {
    pub fn compact(&self) -> String {
        format!(
            "{:04}{:02}{:02}_{:02}{:02}{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }

    pub fn date_iso(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    pub fn log_timestamp(&self) -> String {
        format!(
            "{} {:02}:{:02}:{:02}.{:03}",
            self.date_iso(), self.hour, self.minute, self.second, self.millisecond
        )
    }
}

static PROVIDER: OnceLock<fn() -> LocalTime> = OnceLock::new();

pub fn set_provider(provider: fn() -> LocalTime) {
    let _ = PROVIDER.set(provider);
}

pub fn now() -> LocalTime {
    PROVIDER.get().map(|provider| provider()).unwrap_or_else(utc_now)
}

fn utc_now() -> LocalTime {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let seconds = elapsed.as_secs();
    let days = (seconds / 86_400) as i64;
    let day_seconds = (seconds % 86_400) as i64;
    let (year, month, day) = civil_from_days(days);
    LocalTime {
        year,
        month,
        day,
        hour: (day_seconds / 3_600) as u8,
        minute: ((day_seconds % 3_600) / 60) as u8,
        second: (day_seconds % 60) as u8,
        millisecond: elapsed.subsec_millis() as u16,
    }
}

fn civil_from_days(z: i64) -> (u16, u8, u8) {
    let z = z + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year + if month <= 2 { 1 } else { 0 };
    (year as u16, month as u8, day as u8)
}
