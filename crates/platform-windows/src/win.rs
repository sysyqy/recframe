//! Win32 小工具：宽字符串、QPC 时钟、错误转换、鼠标所在显示器和跨线程句柄。

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::OnceLock;

use recframe_core::error::{Error, Result};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, HMONITOR, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// 把系统调用错误包成带位置的错误。
pub fn win_error(context: &str, err: windows::core::Error) -> Error {
    Error::new(context, err.code().0, err.message())
}

/// 适合放进 `map_err` 的版本。
pub fn fail(context: &'static str) -> impl Fn(windows::core::Error) -> Error {
    move |err| win_error(context, err)
}

pub fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn wide_path(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

pub fn qpc_frequency() -> i64 {
    static FREQUENCY: OnceLock<i64> = OnceLock::new();
    *FREQUENCY.get_or_init(|| {
        let mut value = 0i64;
        let _ = unsafe { QueryPerformanceFrequency(&mut value) };
        value
    })
}

pub fn qpc_now() -> i64 {
    let mut value = 0i64;
    let _ = unsafe { QueryPerformanceCounter(&mut value) };
    value
}

/// QPC 计数换成 100 纳秒单位，和 Media Foundation 的时间轴一致。
pub fn qpc_to_100ns(ticks: i64) -> i64 {
    let frequency = qpc_frequency();
    if frequency <= 0 {
        return 0;
    }
    (ticks as i128 * 10_000_000 / frequency as i128) as i64
}

/// 鼠标所在的显示器。
pub fn monitor_under_cursor() -> Result<HMONITOR> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }.map_err(fail("读取鼠标位置"))?;
    Ok(unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) })
}

/// windows 0.101 的 COM 接口没有标 Send 和 Sync。
/// 这里用到的接口对象都可以跨线程使用：同一个对象同一时刻只有一个线程在用，
/// 帧回调里的设备上下文由互斥锁保护。
pub struct Threaded<T>(pub T);

unsafe impl<T> Send for Threaded<T> {}
unsafe impl<T> Sync for Threaded<T> {}