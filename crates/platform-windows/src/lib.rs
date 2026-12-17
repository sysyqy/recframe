//! RecFrame 的 Windows 平台实现：采集、编码、音频、录制线程、热键和托盘。

pub mod audio;
pub mod autostart;
pub mod capture;
pub mod diagnostics;
pub mod encoder;
pub mod overlay;
pub mod recorder;
pub mod settings_ui;
pub mod targets;
pub mod tray;
pub mod win;

use recframe_core::error::Result;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};

pub use recorder::{record_once, Recorder, RecordingSummary};
pub use tray::run as run_tray;

/// 进程启动时调用一次：按物理像素工作，主线程用 STA。
pub fn init() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(win::fail("初始化主线程 COM"))?;
    }
    Ok(())
}