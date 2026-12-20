//! Windows 本地时间提供方：把 `GetLocalTime` 注入核心层的轻量时间接口。
use recframe_core::time::{self, LocalTime};
use windows::Win32::System::SystemInformation::GetLocalTime;

pub fn init() {
    time::set_provider(local_time);
}

fn local_time() -> LocalTime {
    let st = unsafe { GetLocalTime() };
    LocalTime {
        year: st.wYear,
        month: st.wMonth as u8,
        day: st.wDay as u8,
        hour: st.wHour as u8,
        minute: st.wMinute as u8,
        second: st.wSecond as u8,
        millisecond: st.wMilliseconds,
    }
}
