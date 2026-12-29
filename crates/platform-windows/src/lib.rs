//! RECFrame 的 Windows 平台实现：采集、编码、音频、录制线程、热键和托盘。

pub mod audio;
pub mod autostart;
pub mod camera;
pub mod capture;
pub mod diagnostics;
pub mod encoder;
pub mod overlay;
pub mod recorder;
pub mod modal;
pub mod settings_ui;
pub mod sound;
pub mod time;
pub mod targets;
pub mod tray;
pub mod updater;
pub mod ui;
pub mod win;

use recframe_core::error::Result;
use windows::Win32::Storage::FileSystem::{GetFileType, FILE_TYPE_UNKNOWN};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Console::{AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE};
use windows::Win32::UI::Controls::{InitCommonControlsEx, ICC_STANDARD_CLASSES, ICC_WIN95_CLASSES, INITCOMMONCONTROLSEX};
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};

pub use recorder::{record_once, Recorder, RecordingSummary};
pub use tray::run as run_tray;

/// 命令行模式（如 `--record`、`--version`）时挂回父控制台，不让双击运行出现黑框。
pub fn attach_parent_console() {
    unsafe {
        let has_handle = |kind| {
            GetStdHandle(kind)
                .ok()
                .filter(|h| !h.is_invalid() && GetFileType(*h) != FILE_TYPE_UNKNOWN)
                .is_some()
        };
        if !has_handle(STD_OUTPUT_HANDLE) || !has_handle(STD_ERROR_HANDLE) {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

/// 进程启动时调用一次：按物理像素工作，启用现代通用控件，主线程用 STA。
pub fn init() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES | ICC_WIN95_CLASSES,
        };
        let _ = InitCommonControlsEx(&icc);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(win::fail("初始化主线程 COM"))?;
    }
    Ok(())
}
