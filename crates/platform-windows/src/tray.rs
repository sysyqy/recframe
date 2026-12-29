//! 托盘常驻：隐藏窗口、托盘图标和菜单、全局热键、倒计时、录制状态机，以及与设置窗口、覆盖层的联动。

use std::path::Path;
use std::ffi::{c_void, OsStr};
use std::hash::{Hash, Hasher};
use std::collections::hash_map::DefaultHasher;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use recframe_core::error::{Error, Result};
use recframe_core::log;
use recframe_core::naming;
use recframe_core::settings::{KeyCombo, Settings, SoundStyle, TargetMode};
use recframe_core::state::RecordingState;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, GlobalFree, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS};
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_NOSOUND, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFY_ICON_DATA_FLAGS, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, AppendMenuW, CallNextHookEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, DispatchMessageW, FindWindowExW, GetCursorPos, GetMessageW, GetSystemMetrics, GetWindowThreadProcessId,
    IsWindow, KillTimer, PostMessageW, PostQuitMessage,
    RegisterClassExW, RegisterWindowMessageW, SetForegroundWindow, SetTimer, SetWindowsHookExW, TrackPopupMenu, TranslateMessage,
    UnhookWindowsHookEx, HHOOK, HICON, HWND_MESSAGE, KBDLLHOOKSTRUCT, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, MSG, SM_CXSMICON, TPM_RIGHTBUTTON, WH_KEYBOARD_LL, WM_APP, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU,
    WM_DESTROY, WM_HOTKEY, WM_KEYUP, WM_LBUTTONUP, WM_NULL, WM_QUERYENDSESSION, WM_RBUTTONUP, WM_SYSKEYUP, WM_TIMER, WNDCLASSEXW, SW_SHOWNORMAL,
    WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::autostart;
use crate::diagnostics;
use crate::modal::{self, ModalAction, ModalRole};
use crate::overlay::{Overlay, OverlayMode, ShowSpec};
use crate::recorder::{self, Recorder, RecordingSummary, StartRequest};
use crate::settings_ui;
use crate::sound::{self, Cue};
use crate::targets::{self, TargetChoice};
use crate::ui;
use crate::updater;
use crate::win::{fail, wide, Threaded};

const CLASS_NAME: &str = "RECFrameTrayWindow";
const TRAY_ID: u32 = 1;
const WM_TRAY: u32 = WM_APP + 1;
const WM_RECORDER_STARTED: u32 = WM_APP + 2;
const WM_RECORDER_STOPPED: u32 = WM_APP + 3;
/// 更新检查线程结束后通知主窗口，结果放在 UPDATE_RESULT。
const WM_UPDATE_CHECK: u32 = WM_APP + 4;
/// 自动更新线程结束后通知主窗口，wparam=1 表示已替换程序即将退出。
const WM_UPDATE_APPLY: u32 = WM_APP + 5;
/// 第二次启动时通知已存在的实例把设置窗口调到前台。
const WM_SHOW_SETTINGS: u32 = WM_APP + 6;
/// 独立提示音线程播完“继续”音效后回到主线程恢复录制。
const WM_RESUME_AFTER_CUE: u32 = WM_APP + 7;
const HOTKEY_START: i32 = 1;
const HOTKEY_PAUSE: i32 = 2;
const TIMER_IDLE_DIAG: usize = 1;
const TIMER_COUNTDOWN: usize = 2;
const TIMER_RECORD_DIAG: usize = 3;
const TIMER_HOLD_STOP: usize = 4;
const TIMER_UPDATE: usize = 5;
/// 等采集首帧到达后重播红框展开动画，确保开启“录进成片”时开头动效录得到。
static IDLE_TRIM_TICK: AtomicUsize = AtomicUsize::new(0);
const UPDATE_INTERVAL_MS: u32 = 6 * 60 * 60 * 1000;
const WM_POWERBROADCAST: u32 = 0x0218;
const PBT_APMSUSPEND: usize = 0x0004;
const PBT_APMRESUMESUSPEND: usize = 0x0007;
const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
const ID_TOGGLE: usize = 1001;
const ID_OPEN_FOLDER: usize = 1002;
const ID_QUIT: usize = 1003;
const ID_PAUSE: usize = 1004;
const ID_SETTINGS: usize = 1005;
const ID_OPEN_DIAG: usize = 1006;

/// 资源管理器重启后广播的 TaskbarCreated 消息号，用来重新添加托盘图标。
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static UPDATE_RESULT: Mutex<Option<std::result::Result<Option<updater::Manifest>, String>>> = Mutex::new(None);
/// 后台检查是否在途；防重复点击导致的多次请求与弹窗频闪。
static UPDATE_CHECKING: AtomicBool = AtomicBool::new(false);
/// 本次检查是否由设置页「检查更新」按钮触发；手动触发要把结果弹窗告知用户。
static UPDATE_MANUAL: AtomicBool = AtomicBool::new(false);
static UPDATE_ERROR: Mutex<Option<String>> = Mutex::new(None);
/// 长按停止的截止时间与主键码；None 表示当前没有等待确认的长按。
static HOLD_STOP: Mutex<Option<(Instant, i32)>> = Mutex::new(None);
/// 低级键盘钩子：PrintScreen 这类键用 GetAsyncKeyState 读不到松开，改由钩子记录 keyup。
static HOLD_KEYBOARD_HOOK: AtomicIsize = AtomicIsize::new(0);
static HOLD_STOP_RELEASED: AtomicBool = AtomicBool::new(false);
/// 连按防抖：310ms 内重复触发开始/结束热键只认第一次，避免按两下立刻开始又结束。
static LAST_START_HOTKEY: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_PAUSE_HOTKEY: Mutex<Option<Instant>> = Mutex::new(None);
const HOTKEY_DEBOUNCE_MS: u64 = 310;

unsafe extern "system" fn hold_keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && (wparam.0 as u32 == WM_KEYUP || wparam.0 as u32 == WM_SYSKEYUP) {
        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let target = HOLD_STOP
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|(_, key)| *key))
            .unwrap_or(0);
        if target != 0 && kb.vkCode as i32 == target {
            HOLD_STOP_RELEASED.store(true, Ordering::Relaxed);
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

fn hotkey_debounced(slot: &'static Mutex<Option<Instant>>, what: &str) -> bool {
    let now = Instant::now();
    if let Ok(mut last) = slot.lock() {
        if let Some(prev) = *last {
            if now.duration_since(prev) < Duration::from_millis(HOTKEY_DEBOUNCE_MS) {
                log::info(format!("忽略{what}连按：距上次不足 {HOTKEY_DEBOUNCE_MS} 毫秒"));
                return false;
            }
        }
        *last = Some(now);
    }
    true
}


struct HandOff {
    recorder: Option<Recorder>,
    choice: Option<TargetChoice>,
    error: Option<String>,
    summary: Option<std::result::Result<RecordingSummary, String>>,
    warnings: Vec<String>,
}

static HANDOFF: Mutex<HandOff> = Mutex::new(HandOff {
    recorder: None,
    choice: None,
    error: None,
    summary: None,
    warnings: Vec::new(),
});

struct App {
    hwnd: Threaded<HWND>,
    settings: Settings,
    state: RecordingState,
    recorder: Option<Recorder>,
    overlay: Overlay,
    overlay_shown: bool,
    icons: ui::TrayIcons,
    registered_start: Option<KeyCombo>,
    registered_pause: Option<KeyCombo>,
    hotkey_errors: Vec<String>,
    countdown_left: u32,
    countdown_choice: Option<TargetChoice>,
    pending_stop: bool,
    /// 按下开始热键的时刻，用来在日志里量「红框出现到采集真正开始」的耗时。
    start_requested: Option<std::time::Instant>,
    session_last: Option<TargetChoice>,
    last_picker_choice: Option<TargetChoice>,
    suspend_note: Option<String>,
    /// 普通更新：等空闲时提示或自动安装。
    update_pending: Option<updater::Manifest>,
    /// 强制更新：存在时不允许开始录制，每次启动都会弹窗。
    update_required: Option<updater::Manifest>,
}

unsafe impl Send for App {}

static APP: Mutex<Option<App>> = Mutex::new(None);

/// 托盘常驻，直到用户退出。
pub fn run(settings: Settings) -> Result<()> {
    let Some(_instance) = single_instance()? else {
        notify_existing_instance();
        return Ok(());
    };

    diagnostics::log_environment();
    diagnostics::log("startup-idle", Some(&settings.output_dir), "");

    unsafe {
        let module = GetModuleHandleW(None).map_err(fail("读取程序实例"))?;
        let class_name = wide(CLASS_NAME);
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: HINSTANCE(module.0),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(Error::message("注册窗口类", "RegisterClassExW 返回 0"));
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(class_name.as_ptr()),
            WS_POPUP,
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(HINSTANCE(module.0)),
            None,
        )
        .map_err(fail("创建隐藏窗口"))?;

        if std::env::var_os("RECFRAME_SETTINGS_DIR").is_some() {
            let _ = std::fs::create_dir_all(Settings::settings_dir());
            let _ = std::fs::write(
                Settings::settings_dir().join("tray_hwnd.txt"),
                format!("{}", hwnd.0 as isize),
            );
        }

        let icon_size = GetSystemMetrics(SM_CXSMICON).max(16);
        let icons = ui::TrayIcons::new(icon_size);
        let idle_icon = icons.idle;

        let (registered_start, registered_pause, hotkey_errors) = register_hotkeys(hwnd, &settings);
        let data = tray_data(hwnd, idle_icon, NOTIFY_ICON_DATA_FLAGS(NIF_ICON.0 | NIF_MESSAGE.0 | NIF_TIP.0));
        Shell_NotifyIconW(NIM_ADD, &data).ok().map_err(fail("添加托盘图标"))?;

        let taskbar_name = wide("TaskbarCreated");
        let taskbar_msg = RegisterWindowMessageW(PCWSTR(taskbar_name.as_ptr()));
        TASKBAR_CREATED.store(taskbar_msg, Ordering::Relaxed);

        check_pending_recovery(hwnd, &settings);

        if isolated_test_env() {
            log::info("隔离测试：跳过同步开机启动项")
        } else if let Err(err) = autostart::reconcile(settings.autostart) {
            log::error(format!("同步开机启动项失败：{err}"));
        }

        if let Ok(mut guard) = APP.lock() {
            *guard = Some(App {
                hwnd: Threaded(hwnd),
                settings: settings.clone(),
                state: RecordingState::Idle,
                recorder: None,
                overlay: Overlay::spawn(),
                overlay_shown: false,
                icons,
                registered_start,
                registered_pause,
                hotkey_errors: hotkey_errors.clone(),
                countdown_left: 0,
                countdown_choice: None,
                pending_stop: false,
        start_requested: None,
                session_last: None,
                last_picker_choice: None,
                suspend_note: None,
                update_pending: None,
                update_required: None,
            });
        }
        update_tray_state(hwnd, RecordingState::Idle, "RECFrame");
        let warmup_trim = settings.trim_memory;
        let _ = thread::Builder::new()
            .name("recframe-warmup".to_string())
            .spawn(move || {
                crate::encoder::warmup_mf();
                if warmup_trim {
                    let _ = diagnostics::trim_own_working_set();
                }
            });
        SetTimer(Some(hwnd), TIMER_IDLE_DIAG, 30_000, None);
        SetTimer(Some(hwnd), TIMER_RECORD_DIAG, 2_000, None);
        SetTimer(Some(hwnd), TIMER_UPDATE, UPDATE_INTERVAL_MS, None);
        log::info(format!(
            "程序启动完成：版本={}，日志={}，输出目录={}，热键={} / {}，托盘图标大小={}px",
            updater::current_version(),
            recframe_core::log::default_path().display(),
            settings.output_dir.display(),
            settings.start_stop.describe(),
            settings.pause_resume.describe(),
            icon_size
        ));
        spawn_update_check(hwnd);
        let open_settings_on_start = std::env::var_os("RECFRAME_OPEN_SETTINGS").is_some();
        if open_settings_on_start {
            log::info("RECFRAME_OPEN_SETTINGS 已设置，启动后直接打开设置");
            open_settings(hwnd);
        }
        let mut settings_opened = open_settings_on_start;
        if !hotkey_errors.is_empty() {
            open_settings(hwnd);
            settings_opened = true;
        }
        for error in &hotkey_errors {
            log::error(error.clone());
            notify(hwnd, "快捷键未注册", error);
            let combo = error.split(" 注册失败").next().unwrap_or(error.as_str());
            settings_ui::show_startup_hotkey_error(format!(
                "快捷键未注册：{} 被占用，请重设或关闭占用程序。",
                combo
            ));
        }
        if !settings_opened && hotkey_errors.is_empty() {
            let text = format!("按 {} 开始或结束录制；右键托盘图标打开设置。", settings.start_stop.describe());
            notify(hwnd, "RECFrame 已启动", &text);
        }

        ensure_hold_hook(settings.hold_stop_ms != 0);
        let mut message = MSG::default();
        loop {
            let code = GetMessageW(&mut message, None, 0, 0);
            if code.0 <= 0 {
                break;
            }
            if let Some(settings_hwnd) = settings_ui::window() {
                if settings_ui::dispatch_dialog_message(settings_hwnd, &message) {
                    continue;
                }
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let _ = KillTimer(Some(hwnd), TIMER_IDLE_DIAG);
        let _ = KillTimer(Some(hwnd), TIMER_RECORD_DIAG);
        let _ = KillTimer(Some(hwnd), TIMER_UPDATE);
        let raw_hook = HOLD_KEYBOARD_HOOK.swap(0, Ordering::Relaxed);
        if raw_hook != 0 {
            let _ = UnhookWindowsHookEx(HHOOK(raw_hook as *mut c_void));
        }
    }
    Ok(())
}

/// 第二次双击程序时，不静默退出，而是通知已存在的托盘实例打开并激活设置窗口。
fn notify_existing_instance() {
    let Some(hwnd) = existing_tray_window() else {
        log::info("已经有一个 RECFrame 在运行，但没找到已有托盘窗口，这次启动退出");
        return;
    };
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != 0 {
            let _ = AllowSetForegroundWindow(pid);
        }
        match PostMessageW(Some(hwnd), WM_SHOW_SETTINGS, WPARAM(0), LPARAM(0)) {
            Ok(()) => log::info(format!("已经有一个 RECFrame 在运行，已通知它显示设置窗口（PID {pid}）")),
            Err(err) => log::error(format!("通知已有 RECFrame 打开设置失败：{err}")),
        }
    }
}

fn existing_tray_window() -> Option<HWND> {
    if let Some(dir) = std::env::var_os("RECFRAME_SETTINGS_DIR") {
        let path = std::path::PathBuf::from(dir).join("tray_hwnd.txt");
        if let Ok(text) = std::fs::read_to_string(path) {
            if let Ok(raw) = text.trim().parse::<isize>() {
                let hwnd = HWND(raw as *mut c_void);
                if unsafe { IsWindow(Some(hwnd)).as_bool() } {
                    return Some(hwnd);
                }
            }
        }
    }
    unsafe {
        let class = wide(CLASS_NAME);
        FindWindowExW(Some(HWND_MESSAGE), None, PCWSTR(class.as_ptr()), PCWSTR::null()).ok()
    }
}

fn isolated_test_env() -> bool {
    std::env::var_os("RECFRAME_SETTINGS_DIR").is_some()
}

fn instance_mutex_name(settings_dir: Option<&OsStr>) -> String {
    match settings_dir {
        Some(dir) => {
            let mut hasher = DefaultHasher::new();
            dir.hash(&mut hasher);
            format!("Local\\RECFrameTrayTest_{:016x}", hasher.finish())
        }
        None => String::from("Local\\RECFrameTray"),
    }
}

fn single_instance() -> Result<Option<HANDLE>> {
    let name = instance_mutex_name(std::env::var_os("RECFRAME_SETTINGS_DIR").as_deref());
    let wide_name = wide(&name);
    let handle = unsafe { CreateMutexW(None, true, PCWSTR(wide_name.as_ptr())) }.map_err(fail("创建单实例互斥量"))?;
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { CloseHandle(handle) }.map_err(fail("关闭互斥量"))?;
        return Ok(None);
    }
    Ok(Some(handle))
}

#[cfg(test)]
mod mutex_tests {
    use super::*;

    #[test]
    fn mutex_name_uses_default_or_isolated_hash() {
        assert_eq!(instance_mutex_name(None), "Local\\RECFrameTray");
        let a = instance_mutex_name(Some(OsStr::new("C:\\Temp\\recframe-a")));
        let b = instance_mutex_name(Some(OsStr::new("C:\\Temp\\recframe-b")));
        assert!(a.starts_with("Local\\RECFrameTrayTest_"));
        assert_ne!(a, b);
        assert_eq!(
            instance_mutex_name(Some(OsStr::new("C:\\Temp\\recframe-a"))),
            a
        );
    }
}

unsafe fn tray_data(hwnd: HWND, icon: HICON, flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW {
    let mut data: NOTIFYICONDATAW = std::mem::zeroed();
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = TRAY_ID;
    data.uFlags = flags;
    data.uCallbackMessage = WM_TRAY;
    data.hIcon = icon;
    copy_wide(&mut data.szTip, "RECFrame");
    data
}

fn copy_wide(target: &mut [u16], text: &str) {
    let limit = target.len().saturating_sub(1);
    let mut count = 0;
    for unit in text.encode_utf16() {
        if count >= limit {
            break;
        }
        target[count] = unit;
        count += 1;
    }
    target[count] = 0;
}

fn update_tray_state(hwnd: HWND, state: RecordingState, tip: &str) {
    let icon = APP
        .lock()
        .ok()
        .and_then(|guard| {
            guard.as_ref().map(|app| match state {
                RecordingState::Idle | RecordingState::Stopping => app.icons.idle,
                RecordingState::Countdown | RecordingState::Starting => app.icons.countdown,
                RecordingState::Recording => app.icons.recording,
                RecordingState::Paused => app.icons.paused,
            })
        })
        .unwrap_or_default();
    unsafe {
        let flags = if icon.0.is_null() {
            NOTIFY_ICON_DATA_FLAGS(NIF_TIP.0)
        } else {
            NOTIFY_ICON_DATA_FLAGS(NIF_ICON.0 | NIF_TIP.0)
        };
        let mut data = tray_data(hwnd, icon, flags);
        copy_wide(&mut data.szTip, tip);
        let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

fn notify(hwnd: HWND, title: &str, text: &str) {
    notify_ex(hwnd, title, text, false);
}

/// 托盘气泡通知；with_sound 为 true 时让系统播放通知音。
fn notify_ex(hwnd: HWND, title: &str, text: &str, with_sound: bool) {
    unsafe {
        let mut data = tray_data(hwnd, HICON::default(), NOTIFY_ICON_DATA_FLAGS(NIF_INFO.0));
        copy_wide(&mut data.szInfoTitle, title);
        copy_wide(&mut data.szInfo, text);
        data.dwInfoFlags = if with_sound { NIIF_INFO } else { NIIF_INFO | NIIF_NOSOUND };
        let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

/// 资源管理器重启或任务栏重建后把托盘图标重新加回去。
fn re_add_tray(hwnd: HWND) {
    let (state, icon) = APP
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|app| (app.state, app.icons.idle)))
        .map(|(state, idle)| {
            let icon = APP
                .lock()
                .ok()
                .and_then(|guard| {
                    guard.as_ref().map(|app| match state {
                        RecordingState::Idle | RecordingState::Stopping => app.icons.idle,
                        RecordingState::Countdown | RecordingState::Starting => app.icons.countdown,
                        RecordingState::Recording => app.icons.recording,
                        RecordingState::Paused => app.icons.paused,
                    })
                })
                .unwrap_or(idle);
            (state, icon)
        })
        .unwrap_or((RecordingState::Idle, HICON::default()));
    log::info(format!("检测到任务栏重建，重新添加托盘图标（状态={}）", state.label()));
    unsafe {
        let mut data = tray_data(hwnd, icon, NOTIFY_ICON_DATA_FLAGS(NIF_ICON.0 | NIF_MESSAGE.0 | NIF_TIP.0));
        copy_wide(&mut data.szTip, "RECFrame");
        let _ = Shell_NotifyIconW(NIM_ADD, &data);
    }
}

/// DROPFILES 结构头（20 字节）+ UTF-16 双空结尾文件名列表，和资源管理器“复制文件”写进 CF_HDROP 的格式一致。
fn build_dropfiles_payload(path: &Path) -> Vec<u8> {
    let text = path.to_string_lossy();
    let mut units: Vec<u16> = text.encode_utf16().collect();
    units.push(0); // 字符串结束
    units.push(0); // 文件列表结束（双空）
    let mut payload = Vec::with_capacity(20 + units.len() * 2);
    payload.extend_from_slice(&20u32.to_le_bytes()); // pFiles
    payload.extend_from_slice(&0i32.to_le_bytes()); // pt.x
    payload.extend_from_slice(&0i32.to_le_bytes()); // pt.y
    payload.extend_from_slice(&0i32.to_le_bytes()); // fNC
    payload.extend_from_slice(&1i32.to_le_bytes()); // fWide
    for unit in units {
        payload.extend_from_slice(&unit.to_le_bytes());
    }
    payload
}

unsafe fn clipboard_set_bytes(format: u32, bytes: &[u8]) -> bool {
    let Ok(handle) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else { return false };
    let ptr = GlobalLock(handle);
    if ptr.is_null() {
        let _ = GlobalFree(Some(handle));
        return false;
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, bytes.len());
    let _ = GlobalUnlock(handle);
    if SetClipboardData(format, Some(HANDLE(handle.0))).is_ok() {
        true
    } else {
        let _ = GlobalFree(Some(handle));
        false
    }
}

/// 把录好的视频文件本身放进剪贴板：CF_HDROP 文件列表 + FileNameW，
/// 在聊天软件、资源管理器里 Ctrl+V 得到的是视频文件，不再是路径文字。
fn set_clipboard_video(hwnd: HWND, path: &Path) -> bool {
    let payload = build_dropfiles_payload(path);
    let name_wide = wide("FileNameW");
    unsafe {
        let file_name_format = RegisterClipboardFormatW(PCWSTR(name_wide.as_ptr()));
        if OpenClipboard(Some(hwnd)).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let ok = clipboard_set_bytes(15, &payload); // CF_HDROP = 15
        if file_name_format != 0 {
            let mut units: Vec<u16> = path.to_string_lossy().encode_utf16().collect();
            units.push(0);
            let name_bytes: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
            let _ = clipboard_set_bytes(file_name_format, &name_bytes);
        }
        let effect_name = wide("Preferred DropEffect");
        let effect_format = RegisterClipboardFormatW(PCWSTR(effect_name.as_ptr()));
        if effect_format != 0 {
            let _ = clipboard_set_bytes(effect_format, &1u32.to_le_bytes());
        }
        let _ = CloseClipboard();
        ok
    }
}

fn sound_style_now() -> SoundStyle {
    APP.lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|app| app.settings.sound_style))
        .unwrap_or(SoundStyle::Soft)
}

// ---------------------------------------------------------------------------
// 更新检查与强制更新
// ---------------------------------------------------------------------------

/// 设置页按钮据此显示“检查中…”。
pub fn update_check_in_progress() -> bool {
    UPDATE_CHECKING.load(Ordering::Acquire)
}

fn spawn_update_check(hwnd: HWND) {
    if UPDATE_CHECKING.swap(true, Ordering::Acquire) {
        return;
    }
    let target = Threaded(hwnd);
    let spawned = thread::Builder::new().name("recframe-update-check".to_string()).spawn(move || {
        let target = target;
        let outcome = updater::check();
        match &outcome {
            Ok(Some(manifest)) => log::info(format!(
                "检查更新：发现 v{}（强制={}）：{}",
                manifest.version, manifest.force, manifest.notes
            )),
            Ok(None) => log::info(format!("检查更新：当前 v{} 已是新版", updater::current_version())),
            Err(err) => log::warn(format!("检查更新失败：{err}")),
        }
        if let Ok(mut slot) = UPDATE_RESULT.lock() {
            *slot = Some(outcome);
        }
        let _ = unsafe { PostMessageW(Some(target.0), WM_UPDATE_CHECK, WPARAM(0), LPARAM(0)) };
    });
    if let Err(err) = spawned {
        UPDATE_CHECKING.store(false, Ordering::Release);
        UPDATE_MANUAL.store(false, Ordering::Relaxed);
        log::error(format!("启动检查更新线程失败：{err}"));
        settings_ui::refresh_update_button();
    }
}

/// 设置页“检查更新”按钮调用：立刻后台查一次，结果按原有流程提示或安装。
pub fn manual_update_check() {
    UPDATE_MANUAL.store(true, Ordering::Relaxed);
    let hwnd = APP.lock().ok().and_then(|guard| guard.as_ref().map(|app| app.hwnd.0));
    if let Some(hwnd) = hwnd {
        log::info("设置页请求手动检查更新");
        spawn_update_check(hwnd);
    } else {
        UPDATE_MANUAL.store(false, Ordering::Relaxed);
    }
}

/// 设置窗开着时把模态框挂在设置窗上；否则 modal.rs 会退回独立弹窗，避免挂到隐藏托盘窗后看不见。
fn dialog_parent(hwnd: HWND) -> HWND {
    settings_ui::window().unwrap_or(hwnd)
}

fn modal_info(hwnd: HWND, title: &str, body: &str) {
    let actions = [ModalAction::new("知道了", ModalRole::Primary)];
    let _ = modal::show(dialog_parent(hwnd), title, body, &actions, 0, 0);
}

fn handle_update_result(hwnd: HWND) {
    let Some(outcome) = UPDATE_RESULT.lock().ok().and_then(|mut slot| slot.take()) else { return };
    UPDATE_CHECKING.store(false, Ordering::Release);
    settings_ui::refresh_update_button();
    let manual = UPDATE_MANUAL.swap(false, Ordering::Relaxed);
    match outcome {
        Ok(None) => {
            if manual {
                modal_info(hwnd, "检查更新", "当前已是最新版本。");
            }
        }
        Err(err) => {
            if manual {
                modal_info(hwnd, "检查更新失败", &err);
            }
        }
        Ok(Some(manifest)) => {
            let (state, auto_update) = APP
                .lock()
                .ok()
                .and_then(|guard| guard.as_ref().map(|app| (app.state, app.settings.auto_update)))
                .unwrap_or((RecordingState::Idle, false));
            if manifest.force {
                if let Ok(mut guard) = APP.lock() {
                    if let Some(app) = guard.as_mut() {
                        app.update_required = Some(manifest.clone());
                        app.update_pending = None;
                    }
                }
                if state == RecordingState::Idle {
                    show_force_update_dialog(hwnd, &manifest);
                }
            } else {
                if let Ok(mut guard) = APP.lock() {
                    if let Some(app) = guard.as_mut() {
                        app.update_pending = Some(manifest.clone());
                    }
                }
                if state == RecordingState::Idle {
                    if auto_update {
                        start_update_install(hwnd, manifest);
                    } else if manual {
                        let body = format!("{}\n\n是否现在下载并安装？", manifest.notes);
                        let actions = [
                            ModalAction::new("稍后", ModalRole::Secondary),
                            ModalAction::new("立即更新", ModalRole::Primary),
                        ];
                        let choice = modal::show(dialog_parent(hwnd), &format!("发现新版本 v{}", manifest.version), &body, &actions, 1, 0);
                        if choice == 1 {
                            start_update_install(hwnd, manifest);
                        }
                    } else {
                        notify(
                            hwnd,
                            &format!("发现新版本 v{}", manifest.version),
                            &format!("{}。托盘右键 → 设置 → 检查更新可立即安装。", manifest.notes),
                        );
                    }
                }
            }
        }
    }
}

fn show_force_update_dialog(hwnd: HWND, manifest: &updater::Manifest) {
    let text = format!(
        "RECFrame v{} 是必须更新的版本：\n{}\n\n不更新无法开始录制。",
        manifest.version, manifest.notes
    );
    let actions = [
        ModalAction::new("退出", ModalRole::Secondary),
        ModalAction::new("稍后", ModalRole::Secondary),
        ModalAction::new("立即更新", ModalRole::Primary),
    ];
    let choice = modal::show(dialog_parent(hwnd), "需要更新", &text, &actions, 2, 1);
    if choice == 2 {
        start_update_install(hwnd, manifest.clone());
    } else if choice == 0 {
        let _ = unsafe { DestroyWindow(hwnd) };
    }
}

fn start_update_install(hwnd: HWND, manifest: updater::Manifest) {
    log::info(format!("开始安装更新 v{}", manifest.version));
    notify(hwnd, &format!("正在更新到 v{}", manifest.version), "下载完成后会自动重启 RECFrame。");
    let target = Threaded(hwnd);
    let _ = thread::Builder::new().name("recframe-update-install".to_string()).spawn(move || {
        let target = target;
        let result = updater::download_staged(&manifest).and_then(|path| updater::apply_and_restart(&path));
        match &result {
            Ok(()) => {
                let _ = unsafe { PostMessageW(Some(target.0), WM_UPDATE_APPLY, WPARAM(1), LPARAM(0)) };
            }
            Err(err) => {
                log::error(format!("更新失败：{err}"));
                if let Ok(mut slot) = UPDATE_ERROR.lock() {
                    *slot = Some(err.clone());
                }
                let _ = unsafe { PostMessageW(Some(target.0), WM_UPDATE_APPLY, WPARAM(0), LPARAM(0)) };
            }
        }
    });
}

fn check_pending_recovery(hwnd: HWND, settings: &Settings) {
    let cache = settings.cache_dir();
    if let Some(path) = recorder::pending_recovery(&cache) {
        if path.exists() {
            log::error(format!("发现上次异常中断的录制文件：{}", path.display()));
            notify(
                hwnd,
                "发现未完成的录制",
                &format!("上次录制没有正常结束。文件保留在 {}，可能无法直接播放。", path.display()),
            );
        }
        recorder::clear_recovery_marker(&cache);
    }
}

// ---------------------------------------------------------------------------
// 热键
// ---------------------------------------------------------------------------

fn register_hotkeys(hwnd: HWND, settings: &Settings) -> (Option<KeyCombo>, Option<KeyCombo>, Vec<String>) {
    let mut errors = Vec::new();
    let mut start_ok = None;
    let mut pause_ok = None;
    if std::env::var_os("RECFRAME_DISABLE_HOTKEYS").is_some() {
        log::info("RECFRAME_DISABLE_HOTKEYS 已设置：跳过注册全局热键");
        return (start_ok, pause_ok, errors);
    }
    unsafe {
        let combo = settings.start_stop;
        match RegisterHotKey(Some(hwnd), HOTKEY_START, HOT_KEY_MODIFIERS(combo.modifiers), combo.key) {
            Ok(()) => {
                start_ok = Some(combo);
                log::info(format!("已注册热键：{} 开始/结束", combo.describe()));
            }
            Err(err) => errors.push(format!("{} 注册失败（可能被系统或其他程序占用）：{}", combo.describe(), err.message())),
        }
        let combo = settings.pause_resume;
        match RegisterHotKey(Some(hwnd), HOTKEY_PAUSE, HOT_KEY_MODIFIERS(combo.modifiers), combo.key) {
            Ok(()) => {
                pause_ok = Some(combo);
                log::info(format!("已注册热键：{} 暂停/继续", combo.describe()));
            }
            Err(err) => errors.push(format!("{} 注册失败（可能被系统或其他程序占用）：{}", combo.describe(), err.message())),
        }
    }
    (start_ok, pause_ok, errors)
}

fn unregister_all(hwnd: HWND) {
    unsafe {
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_START);
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_PAUSE);
    }
}

fn ensure_hold_hook(enabled: bool) {
    unsafe {
        let raw = HOLD_KEYBOARD_HOOK.load(Ordering::Relaxed);
        if enabled && raw == 0 {
            if let Ok(module_handle) = GetModuleHandleW(None) {
                match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hold_keyboard_hook), Some(HINSTANCE(module_handle.0)), 0) {
                    Ok(hook) => {
                        HOLD_KEYBOARD_HOOK.store(hook.0 as isize, Ordering::Relaxed);
                        log::info("长按停止已启用：安装低级键盘钩子");
                    }
                    Err(err) => log::error(format!("安装长按松开检测钩子失败：{err}")),
                }
            }
        } else if !enabled && raw != 0 {
            let _ = UnhookWindowsHookEx(HHOOK(raw as *mut c_void));
            HOLD_KEYBOARD_HOOK.store(0, Ordering::Relaxed);
            log::info("单击停止：低级键盘钩子已卸载");
        } else if enabled {
            log::info("长按停止已启用：低级键盘钩子保持挂载");
        } else {
            log::info("单击停止：未安装低级键盘钩子");
        }
    }
}

/// 设置窗口点保存时调用：写设置、切换热键与开机启动；热键注册失败时恢复原组合并返回说明。
pub fn apply_ui_settings(new_settings: Settings) -> std::result::Result<(), String> {
    let (hwnd, old_start, old_pause, old_settings) = {
        let Ok(guard) = APP.lock() else {
            return Err("程序状态不可用。".to_string());
        };
        let Some(app) = guard.as_ref() else {
            return Err("程序状态不可用。".to_string());
        };
        (app.hwnd.0, app.registered_start, app.registered_pause, app.settings.clone())
    };
    let hotkeys_changed = new_settings.start_stop != old_settings.start_stop
        || new_settings.pause_resume != old_settings.pause_resume
        || old_start.is_none()
        || old_pause.is_none();
    let (start_ok, pause_ok) = if hotkeys_changed {
        unregister_all(hwnd);
        let (s_ok, p_ok, errors) = register_hotkeys(hwnd, &new_settings);
        if !errors.is_empty() {
            unregister_all(hwnd);
            let mut restored_start = None;
            let mut restored_pause = None;
            unsafe {
                if let Some(combo) = old_start {
                    if RegisterHotKey(Some(hwnd), HOTKEY_START, HOT_KEY_MODIFIERS(combo.modifiers), combo.key).is_ok() {
                        restored_start = Some(combo);
                    }
                }
                if let Some(combo) = old_pause {
                    if RegisterHotKey(Some(hwnd), HOTKEY_PAUSE, HOT_KEY_MODIFIERS(combo.modifiers), combo.key).is_ok() {
                        restored_pause = Some(combo);
                    }
                }
            }
            if let Ok(mut guard) = APP.lock() {
                if let Some(app) = guard.as_mut() {
                    app.registered_start = restored_start;
                    app.registered_pause = restored_pause;
                }
            }
            return Err(errors.join("\n"));
        }
        (s_ok, p_ok)
    } else {
        (old_start, old_pause)
    };
    if !isolated_test_env() && new_settings.autostart != old_settings.autostart {
        if let Err(err) = autostart::reconcile(new_settings.autostart) {
            log::error(format!("开机启动项设置失败：{err}"));
            return Err(format!("开机启动项设置失败：{err}"));
        }
    }
    if let Err(err) = new_settings.save() {
        log::error(format!("保存设置失败：{err}"));
        return Err(format!("设置文件写入失败：{err}"));
    }
    let state_after = if let Ok(mut guard) = APP.lock() {
        if let Some(app) = guard.as_mut() {
            app.settings = new_settings.clone();
            app.registered_start = start_ok;
            app.registered_pause = pause_ok;
            app.hotkey_errors.clear();
            Some(app.state)
        } else {
            None
        }
    } else {
        None
    };
    if new_settings.hold_stop_ms != old_settings.hold_stop_ms {
        ensure_hold_hook(new_settings.hold_stop_ms != 0);
    }
    log::info(format!(
        "设置已更新：保存目录={}，帧率={}，分辨率={}，编码={}，目标={}，倒计时={}秒，开机启动={}，边框={}({})，边框录入成片={}，时间码录入成片={}，提示音={}，复制视频文件={}，保存通知={}，长按停止={}ms，自动更新={}，摄像头={}",
        new_settings.output_dir.display(),
        new_settings.fps.describe(),
        new_settings.resolution.describe(),
        new_settings.codec.describe(),
        new_settings.target.describe(),
        new_settings.countdown_seconds,
        new_settings.autostart,
        new_settings.show_border,
        new_settings.border_width.describe(),
        new_settings.record_border,
        new_settings.record_control_bar,
        new_settings.sound_style.describe(),
        new_settings.copy_path,
        new_settings.notify_saved,
        new_settings.hold_stop_ms,
        new_settings.auto_update,
        new_settings.camera_enabled
    ));
    if new_settings.auto_update && !old_settings.auto_update {
        spawn_update_check(hwnd);
    }
    if state_after == Some(RecordingState::Idle) && hotkeys_changed {
        update_tray_state(hwnd, RecordingState::Idle, "RECFrame");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 主窗口消息
// ---------------------------------------------------------------------------

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let taskbar_msg = TASKBAR_CREATED.load(Ordering::Relaxed);
    if taskbar_msg != 0 && message == taskbar_msg {
        re_add_tray(hwnd);
        return LRESULT(0);
    }
    match message {
        WM_HOTKEY => {
            match wparam.0 as i32 {
                HOTKEY_START => {
                    if hotkey_debounced(&LAST_START_HOTKEY, "开始/结束热键") {
                        on_start_hotkey(hwnd);
                    }
                }
                HOTKEY_PAUSE => {
                    if hotkey_debounced(&LAST_PAUSE_HOTKEY, "暂停热键") {
                        on_pause_resume(hwnd);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_SHOW_SETTINGS => {
            open_settings(hwnd);
            LRESULT(0)
        }
        WM_RESUME_AFTER_CUE => {
            finish_resume(hwnd);
            LRESULT(0)
        }
        WM_TRAY => {
            let event = lparam.0 as u32;
            if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                show_menu(hwnd);
            } else if event == WM_LBUTTONUP {
                open_settings(hwnd);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            match wparam.0 & 0xFFFF {
                ID_TOGGLE => on_start_stop(hwnd),
                ID_PAUSE => on_pause_resume(hwnd),
                ID_SETTINGS => open_settings(hwnd),
                ID_OPEN_FOLDER => open_output_folder(),
                ID_OPEN_DIAG => open_diagnostics(),
                ID_QUIT => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_RECORDER_STARTED => {
            started(hwnd, wparam.0 != 0);
            LRESULT(0)
        }
        WM_RECORDER_STOPPED => {
            stopped(hwnd, wparam.0 != 0);
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_IDLE_DIAG => {
                    let mut do_trim = false;
                    if let Ok(guard) = APP.lock() {
                        if let Some(app) = guard.as_ref() {
                            if app.state == RecordingState::Idle {
                                let tag = if settings_ui::is_open() { "settings-idle" } else { "idle" };
                                diagnostics::log(tag, Some(&app.settings.output_dir), "");
                                // 每 5 分钟给空闲进程收一次工作集，设置窗口开着时不碰它。
                                let tick = IDLE_TRIM_TICK.fetch_add(1, Ordering::Relaxed) + 1;
                                if tick % 10 == 0 && !settings_ui::is_open() && app.settings.trim_memory {
                                    do_trim = true;
                                }
                            }
                        }
                    }
                    if do_trim {
                        if let Ok((before, after)) = diagnostics::trim_own_working_set() {
                            if before - after > 1.0 {
                                log::info(format!("空闲内存回收：工作集 {before:.1} MB → {after:.1} MB"));
                            }
                        }
                    }
                }
                TIMER_COUNTDOWN => countdown_tick(hwnd),
                TIMER_RECORD_DIAG => {
                    if let Ok(guard) = APP.lock() {
                        if let Some(app) = guard.as_ref() {
                            if matches!(
                                app.state,
                                RecordingState::Starting | RecordingState::Recording | RecordingState::Paused
                            ) {
                                diagnostics::log(
                                    "recording-active",
                                    Some(&app.settings.output_dir),
                                    &format!("state={}", app.state.label()),
                                );
                            }
                        }
                    }
                }
                TIMER_HOLD_STOP => hold_stop_tick(hwnd),
                TIMER_UPDATE => spawn_update_check(hwnd),
                _ => {}
            }
            LRESULT(0)
        }
        WM_UPDATE_CHECK => {
            handle_update_result(hwnd);
            LRESULT(0)
        }
        WM_UPDATE_APPLY => {
            if wparam.0 != 0 {
                log::info("更新包已就位，退出当前进程交给新版本接管");
                let _ = DestroyWindow(hwnd);
            } else {
                let err = UPDATE_ERROR.lock().ok().and_then(|mut slot| slot.take()).unwrap_or_else(|| "未知错误".to_string());
                notify(
                    hwnd,
                    "自动更新失败",
                    &format!("{err}。可以到 {} 手动下载新版。", updater::RELEASES_PAGE),
                );
            }
            LRESULT(0)
        }
        WM_QUERYENDSESSION => {
            graceful_stop_for_session();
            LRESULT(1)
        }
        WM_POWERBROADCAST => {
            handle_power(hwnd, wparam.0);
            LRESULT(1)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            cleanup(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn post(target: Threaded<HWND>, message: u32, ok: bool) {
    let _ = unsafe { PostMessageW(Some(target.0), message, WPARAM(usize::from(ok)), LPARAM(0)) };
}

/// 开始键按下：录屏中且开启“长按确认”时，等主键按住满阈值才停止；其余情况按单击处理。
fn on_start_hotkey(hwnd: HWND) {
    let (state, hold_ms, key) = APP
        .lock()
        .ok()
        .and_then(|guard| {
            guard
                .as_ref()
                .map(|app| (app.state, app.settings.hold_stop_ms, app.settings.start_stop.key as i32))
        })
        .unwrap_or((RecordingState::Idle, 0, 0));
    if matches!(state, RecordingState::Recording | RecordingState::Paused) && hold_ms > 0 {
        let deadline = Instant::now() + Duration::from_millis(u64::from(hold_ms));
        HOLD_STOP_RELEASED.store(false, Ordering::Relaxed);
        if let Ok(mut slot) = HOLD_STOP.lock() {
            *slot = Some((deadline, key));
        }
        unsafe {
            SetTimer(Some(hwnd), TIMER_HOLD_STOP, 40, None);
        }
        log::info(format!("开始键按下，需要按住 {} 毫秒才会停止录制", hold_ms));
        return;
    }
    on_start_stop(hwnd);
}

fn hold_stop_tick(hwnd: HWND) {
    let mut fire = false;
    let mut cancelled = false;
    if let Ok(mut slot) = HOLD_STOP.lock() {
        match *slot {
            Some((deadline, key)) => {
                // 装了低级键盘钩子就信钩子的 keyup；否则退回 GetAsyncKeyState（F9 等普通键可用）。
                let hook_active = HOLD_KEYBOARD_HOOK.load(Ordering::Relaxed) != 0;
                let is_down = if hook_active {
                    !HOLD_STOP_RELEASED.load(Ordering::Relaxed)
                } else {
                    (unsafe { GetAsyncKeyState(key) } as u16 & 0x8000) != 0
                };
                if !is_down {
                    *slot = None;
                    cancelled = true;
                } else if Instant::now() >= deadline {
                    *slot = None;
                    fire = true;
                }
            }
            None => cancelled = true,
        }
    }
    if cancelled || fire {
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_HOLD_STOP);
        }
    }
    if cancelled {
        log::info("按键提前松开，取消停止");
    }
    if fire {
        let recording = APP
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|app| matches!(app.state, RecordingState::Recording | RecordingState::Paused)))
            .unwrap_or(false);
        if recording {
            log::info("长按达到阈值，停止录制");
            on_start_stop(hwnd);
        }
    }
}

fn on_start_stop(hwnd: HWND) {
    let (state, settings, required_update) = {
        let Ok(guard) = APP.lock() else { return };
        let Some(app) = guard.as_ref() else { return };
        (app.state, app.settings.clone(), app.update_required.clone())
    };
    if state == RecordingState::Idle {
        if let Some(manifest) = required_update {
            log::info("当前必须先更新才能录制，再次弹出更新提示");
            show_force_update_dialog(hwnd, &manifest);
            return;
        }
    }
    match state {
        RecordingState::Idle => {
            let last_choice = APP.lock().ok().and_then(|guard| guard.as_ref().and_then(|app| app.session_last.clone()));
            start_flow(hwnd, &settings, last_choice);
        }
        RecordingState::Countdown => {
            cancel_countdown(hwnd);
        }
        RecordingState::Starting => {
            if let Ok(mut guard) = APP.lock() {
                if let Some(app) = guard.as_mut() {
                    app.pending_stop = true;
                }
            }
        }
        RecordingState::Recording | RecordingState::Paused => {
            stop_flow(hwnd);
        }
        RecordingState::Stopping => {}
    }
}

fn resolve_choice_for_start(
    hwnd: HWND,
    settings: &Settings,
    session_last: Option<TargetChoice>,
) -> Option<(TargetChoice, Option<String>)> {
    match settings.target {
        TargetMode::Mouse => match targets::mouse_monitor() {
            Ok(monitor) => Some((TargetChoice::Monitor(monitor.index), None)),
            Err(err) => {
                notify(hwnd, "无法开始录制", &err.to_string());
                None
            }
        },
        TargetMode::Ask => {
            let last = APP.lock().ok().and_then(|guard| guard.as_ref().and_then(|app| app.last_picker_choice.clone()));
            match targets::ask(hwnd, last.as_ref()) {
                Some(choice) => {
                    if let Ok(mut guard) = APP.lock() {
                        if let Some(app) = guard.as_mut() {
                            app.last_picker_choice = Some(choice.clone());
                        }
                    }
                    Some((choice, None))
                }
                None => None,
            }
        }
        TargetMode::Last => {
            if let Some(choice) = session_last {
                return Some((choice, None));
            }
            match settings.last_target {
                Some(saved) => Some((targets::choice_from_saved(saved), None)),
                None => match targets::mouse_monitor() {
                    Ok(monitor) => Some((TargetChoice::Monitor(monitor.index), Some("还没有上次目标，这次录鼠标所在的显示器".to_string()))),
                    Err(err) => {
                        notify(hwnd, "无法开始录制", &err.to_string());
                        None
                    }
                },
            }
        }
    }
}

fn start_flow(hwnd: HWND, settings: &Settings, session_last: Option<TargetChoice>) {
    let Some((choice, warning)) = resolve_choice_for_start(hwnd, settings, session_last) else {
        return;
    };
    if let Some(warning) = warning {
        log::info(warning);
    }
    if settings.countdown_seconds > 0 {
        let target = match targets::resolve(&choice) {
            Ok(target) => target,
            Err(err) => {
                notify(hwnd, "无法开始录制", &err.to_string());
                return;
            }
        };
        let left = settings.countdown_seconds;
        if let Ok(mut guard) = APP.lock() {
            if let Some(app) = guard.as_mut() {
                app.state = RecordingState::Countdown;
                app.countdown_left = left;
                app.countdown_choice = Some(choice);
                app.pending_stop = false;
                if settings.show_border {
                    app.overlay.show(overlay_spec(
                        target.rect,
                        OverlayMode::Countdown(app.countdown_left),
                        settings,
                    ));
                    app.overlay_shown = true;
                }
                log::info(format!("开始倒计时：{} 秒", app.countdown_left));
                unsafe {
                    SetTimer(Some(hwnd), TIMER_COUNTDOWN, 1000, None);
                }
            }
        }
        update_tray_state(hwnd, RecordingState::Countdown, &format!("RECFrame · 倒计时 {left} 秒"));
        return;
    }
    begin_recording(hwnd, settings, choice);
}

fn countdown_tick(hwnd: HWND) {
    let mut begin: Option<(Settings, TargetChoice)> = None;
    let mut left_now: Option<u32> = None;
    if let Ok(mut guard) = APP.lock() {
        let Some(app) = guard.as_mut() else { return };
        if app.state != RecordingState::Countdown {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_COUNTDOWN);
            }
            return;
        }
        if app.countdown_left > 1 {
            app.countdown_left -= 1;
            let seconds = app.countdown_left;
            if app.overlay_shown {
                app.overlay.set_mode(OverlayMode::Countdown(seconds));
            }
            left_now = Some(seconds);
        } else {
            let settings = app.settings.clone();
            let Some(choice) = app.countdown_choice.take() else {
                app.state = RecordingState::Idle;
                return;
            };
            app.state = RecordingState::Starting;
            app.countdown_left = 0;
            begin = Some((settings, choice));
        }
    }
    if let Some(seconds) = left_now {
        update_tray_state(hwnd, RecordingState::Countdown, &format!("RECFrame · 倒计时 {seconds} 秒"));
    }
    if let Some((settings, choice)) = begin {
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_COUNTDOWN);
        }
        begin_recording(hwnd, &settings, choice);
    }
}

fn cancel_countdown(hwnd: HWND) {
    if let Ok(mut guard) = APP.lock() {
        if let Some(app) = guard.as_mut() {
            app.state = RecordingState::Idle;
            app.countdown_left = 0;
            app.countdown_choice = None;
            app.overlay.hide();
            app.overlay_shown = false;
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_COUNTDOWN);
            }
            log::info("倒计时已取消");
        }
    }
    update_tray_state(hwnd, RecordingState::Idle, "RECFrame");
}

fn overlay_spec(rect: windows::Win32::Foundation::RECT, mode: OverlayMode, settings: &Settings) -> ShowSpec {
    ShowSpec {
        rect,
        mode,
        start_stop: settings.start_stop.describe(),
        pause_resume: settings.pause_resume.describe(),
        exclude_border: !settings.record_border,
        exclude_bar: !settings.record_control_bar,
        border_px: settings.border_width.px(),
    }
}

fn begin_recording(hwnd: HWND, settings: &Settings, choice: TargetChoice) {
    // 按下开始键立即显示红框或切换倒计时状态，消除后台初始化带来的 1 秒视觉等待。
    let immediate_rect = targets::resolve(&choice).ok().map(|t| t.rect);
    if let Ok(mut guard) = APP.lock() {
        if let Some(app) = guard.as_mut() {
            app.state = RecordingState::Starting;
            app.pending_stop = false;
            app.start_requested = Some(std::time::Instant::now());
            if settings.show_border {
                if app.overlay_shown {
                    app.overlay.set_mode(OverlayMode::Recording);
                } else if let Some(rect) = immediate_rect {
                    app.overlay.show(overlay_spec(rect, OverlayMode::Recording, settings));
                    app.overlay_shown = true;
                }
            }
        }
    }
    update_tray_state(hwnd, RecordingState::Starting, "RECFrame · 正在启动录制…");
    let settings = settings.clone();
    let target_handle = Threaded(hwnd);
    thread::spawn(move || {
        // 只有同时开启系统声音/麦克风时才等开始提示音播完，避免提示音被录进音轨；
        // 不录音频时提示音直接异步播放，不再让红框、画面和提示音多等将近半秒。
        let start_style = settings.sound_style;
        let pre_audio_wait = if settings.sound_effects {
            if settings.record_system_audio || settings.record_microphone {
                thread::Builder::new()
                    .name("recframe-cue".to_string())
                    .spawn(move || {
                        sound::play_sync_style(Cue::Start, start_style);
                        std::thread::sleep(std::time::Duration::from_millis(35));
                    })
                    .ok()
            } else {
                sound::play_async_style(Cue::Start, start_style);
                None
            }
        } else {
            None
        };
        let outcome = (|| -> Result<(Recorder, Vec<String>)> {
            let plan = recorder::resolve_output_dir(&settings)?;
            let target = targets::resolve(&choice)?;
            let path = naming::unique_path(&plan.dir, &recframe_core::time::now());
            let mut warnings = Vec::new();
            if let Some(warning) = plan.warning {
                warnings.push(warning);
            }
            let recorder = recorder::start(StartRequest {
                settings: &settings,
                target: &target,
                path,
                output_dir: plan.dir,
                warnings,
                pre_audio_wait,
            })?;
            Ok((recorder, Vec::new()))
        })();
        match outcome {
            Ok((recorder, warnings)) => {
                if let Ok(mut handoff) = HANDOFF.lock() {
                    handoff.recorder = Some(recorder);
                    handoff.choice = Some(choice);
                    handoff.error = None;
                    handoff.warnings = warnings;
                }
                post(target_handle, WM_RECORDER_STARTED, true);
            }
            Err(err) => {
                log::error(format!("启动录制失败：{err}"));
                if let Ok(mut handoff) = HANDOFF.lock() {
                    handoff.error = Some(err.to_string());
                }
                post(target_handle, WM_RECORDER_STARTED, false);
            }
        }
    });
}

fn started(hwnd: HWND, ok: bool) {
    let mut stop_now = false;
    if ok {
        let mut handoff = match HANDOFF.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        let recorder = handoff.recorder.take();
        let choice = handoff.choice.take();
        let warnings = std::mem::take(&mut handoff.warnings);
        drop(handoff);
        let (Some(recorder), Some(choice)) = (recorder, choice) else {
            return;
        };
        let mut warnings_to_show = warnings.clone();
        if let Ok(mut guard) = APP.lock() {
            let Some(app) = guard.as_mut() else { return };
            app.recorder = Some(recorder);
            app.session_last = Some(choice.clone());
            if let Some(saved) = match &choice {
                TargetChoice::Monitor(index) => Some(recframe_core::settings::SavedTarget::Monitor(*index)),
                TargetChoice::Region { rect } => Some(recframe_core::settings::SavedTarget::Region {
                    x: rect.left,
                    y: rect.top,
                    width: (rect.right - rect.left) as u32,
                    height: (rect.bottom - rect.top) as u32,
                }),
                TargetChoice::Window { .. } => None,
            } {
                if app.settings.last_target != Some(saved) {
                    app.settings.last_target = Some(saved);
                    let _ = app.settings.save();
                }
            }
            app.state = RecordingState::Recording;
            let settings = app.settings.clone();
            let rect = app.recorder.as_ref().map(|r| r.target_rect()).unwrap_or_default();
            if app.overlay_shown {
                // 状态切换只变色/淡入，不重播进入动画；进入动画只随新会话播一次。
                app.overlay.set_mode(OverlayMode::Recording);
            } else if settings.show_border {
                app.overlay.show(overlay_spec(rect, OverlayMode::Recording, &settings));
                app.overlay_shown = true;
            }
            if let Some(t) = app.start_requested.take() {
                log::info(format!("录制就绪耗时 {:.0} ms", t.elapsed().as_secs_f64() * 1000.0));
            }
            stop_now = app.pending_stop;
            app.pending_stop = false;
        }
        update_tray_state(hwnd, RecordingState::Recording, "RECFrame · 正在录制");
        if let Some(first) = warnings_to_show.drain(..).next() {
            notify(hwnd, "录制提示", &first);
        }
        if stop_now {
            stop_flow(hwnd);
        }
    } else {
        let message = HANDOFF
            .lock()
            .ok()
            .and_then(|mut guard| guard.error.take())
            .unwrap_or_else(|| "未知错误".to_string());
        if let Ok(mut guard) = APP.lock() {
            if let Some(app) = guard.as_mut() {
                app.state = RecordingState::Idle;
                app.pending_stop = false;
                if app.overlay_shown {
                    app.overlay.hide();
                    app.overlay_shown = false;
                }
            }
        }
        update_tray_state(hwnd, RecordingState::Idle, "RECFrame");
        notify(hwnd, "启动录制失败", &message);
    }
}

fn on_pause_resume(hwnd: HWND) {
    let mut changed: Option<(RecordingState, bool)> = None;
    let mut resume_cue: Option<(bool, SoundStyle)> = None;
    if let Ok(mut guard) = APP.lock() {
        let Some(app) = guard.as_mut() else { return };
        match app.state {
            RecordingState::Recording => {
                if let Some(recorder) = app.recorder.as_ref() {
                    recorder.pause();
                }
                app.state = RecordingState::Paused;
                if app.overlay_shown {
                    app.overlay.set_mode(OverlayMode::Paused);
                }
                log::info(format!(
                    "录制已暂停：输出目录 {}，暂停键 {}",
                    app.settings.output_dir.display(),
                    app.settings.pause_resume.describe()
                ));
                changed = Some((RecordingState::Paused, app.settings.sound_effects));
            }
            RecordingState::Paused => {
                let wait_audio = app.settings.record_system_audio || app.settings.record_microphone;
                if app.settings.sound_effects {
                    resume_cue = Some((wait_audio, app.settings.sound_style));
                } else {
                    resume_cue = Some((false, app.settings.sound_style));
                }
            }
            _ => {}
        }
    }
    if let Some((state, play_pause)) = changed {
        if state == RecordingState::Paused {
            if play_pause {
                sound::play_async_style(Cue::Pause, sound_style_now());
            }
            update_tray_state(hwnd, RecordingState::Paused, "RECFrame · 已暂停");
        }
        return;
    }
    if let Some((wait_audio, style)) = resume_cue {
        let play = APP.lock().ok().and_then(|g| g.as_ref().map(|a| a.settings.sound_effects)).unwrap_or(false);
        if play && wait_audio {
            // 在独立线程里播放“继续”提示音，不阻塞主消息循环与设置窗口。
            let target = Threaded(hwnd);
            let _ = thread::Builder::new().name("recframe-resume-cue".to_string()).spawn(move || {
                let target = target;
                sound::play_sync_style(Cue::Resume, style);
                std::thread::sleep(std::time::Duration::from_millis(25));
                let _ = unsafe { PostMessageW(Some(target.0), WM_RESUME_AFTER_CUE, WPARAM(0), LPARAM(0)) };
            });
        } else {
            if play {
                sound::play_async_style(Cue::Resume, style);
            }
            finish_resume(hwnd);
        }
    }
}

fn finish_resume(hwnd: HWND) {
    let mut resumed = false;
    if let Ok(mut guard) = APP.lock() {
        if let Some(app) = guard.as_mut() {
            if app.state == RecordingState::Paused {
                if let Some(recorder) = app.recorder.as_ref() {
                    recorder.resume();
                }
                app.state = RecordingState::Recording;
                if app.overlay_shown {
                    app.overlay.set_mode(OverlayMode::Recording);
                }
                log::info("录制已继续");
                resumed = true;
            }
        }
    }
    if resumed {
        update_tray_state(hwnd, RecordingState::Recording, "RECFrame · 正在录制");
    }
}

fn stop_flow(hwnd: HWND) {
    let recorder = {
        let Ok(mut guard) = APP.lock() else { return };
        let Some(app) = guard.as_mut() else { return };
        let Some(recorder) = app.recorder.take() else {
            app.state = RecordingState::Idle;
            return;
        };
        app.state = RecordingState::Stopping;
        app.overlay.hide();
        app.overlay_shown = false;
        recorder
    };
    update_tray_state(hwnd, RecordingState::Stopping, "RECFrame · 正在保存…");
    let target = Threaded(hwnd);
    thread::spawn(move || {
        let result = recorder.stop().map_err(|err| err.to_string());
        let ok = result.is_ok();
        if let Ok(mut handoff) = HANDOFF.lock() {
            handoff.summary = Some(result);
        }
        post(target, WM_RECORDER_STOPPED, ok);
    });
}

fn stopped(hwnd: HWND, ok: bool) {
    let summary = HANDOFF.lock().ok().and_then(|mut guard| guard.summary.take());
    let mut pending_update: Option<updater::Manifest> = None;
    let (settings, should_auto_update) = if let Ok(mut guard) = APP.lock() {
        if let Some(app) = guard.as_mut() {
            app.state = RecordingState::Idle;
            if app.overlay_shown {
                app.overlay.hide();
                app.overlay_shown = false;
            }
            if app.settings.auto_update && app.update_required.is_none() {
                pending_update = app.update_pending.take();
            }
            (app.settings.clone(), pending_update.is_some())
        } else {
            (Settings::default(), false)
        }
    } else {
        (Settings::default(), false)
    };
    update_tray_state(hwnd, RecordingState::Idle, "RECFrame");
    match summary {
        Some(Ok(summary)) => {
            if settings.sound_effects {
                sound::play_async_style(Cue::Stop, settings.sound_style);
            }
            let full_path = summary.path.display().to_string();
            let copied = settings.copy_path && set_clipboard_video(hwnd, &summary.path);
            if settings.copy_path && !copied {
                log::error("复制视频到剪贴板失败：剪贴板被其他程序占用");
            }
            let size_mb = summary.bytes as f64 / (1024.0 * 1024.0);
            log::info(format!(
                "录制已保存：{}（{}×{}，{:.1} 秒，{:.2} MB，{} 帧，丢帧 {}），剪贴板={}，通知={}，提示音={}",
                full_path,
                summary.width,
                summary.height,
                summary.seconds,
                size_mb,
                summary.video_frames,
                summary.dropped_frames,
                copied,
                settings.notify_saved || !summary.warnings.is_empty(),
                settings.sound_effects
            ));
            if settings.notify_saved || !summary.warnings.is_empty() {
                let title = if summary.warnings.is_empty() { "录制已保存" } else { "录制已保存（有提示）" };
                let mut text = format!(
                    "{}\n{:.1} 秒 · {:.2} MB{}",
                    full_path,
                    summary.seconds,
                    size_mb,
                    if copied { " · 视频已复制到剪贴板" } else { "" }
                );
                if !summary.warnings.is_empty() {
                    text.push_str(&format!("\n{}", summary.warnings.join("；")));
                }
                // 已经播放自己的提示音时不让系统再响一次。
                notify_ex(hwnd, title, &text, !settings.sound_effects);
            }
            diagnostics::log("after-stop-idle", Some(summary.path.parent().unwrap_or(std::path::Path::new("."))), "");
            if should_auto_update {
                if let Some(manifest) = pending_update {
                    start_update_install(hwnd, manifest);
                }
            }
        }
        Some(Err(message)) => {
            if message.contains("已忽略") {
                log::info(format!("录像太短，已忽略：{message}"));
            } else {
                log::error(format!("保存录制失败：{message}"));
                notify(hwnd, "保存失败", &message);
            }
        }
        None => {
            let _ = ok;
        }
    }
}

fn open_settings(hwnd: HWND) {
    let settings = APP.lock().ok().and_then(|guard| guard.as_ref().map(|app| app.settings.clone()));
    if let Some(settings) = settings {
        settings_ui::open(hwnd, &settings);
    }
}

fn wide_text(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

unsafe fn shell_open(file: &str, parameters: Option<&str>) -> bool {
    let file_wide = wide_text(file);
    let params_wide = parameters.map(wide_text);
    let params_ptr = match &params_wide {
        Some(params) => PCWSTR(params.as_ptr()),
        None => PCWSTR::null(),
    };
    let handle = ShellExecuteW(
        None,
        windows::core::w!("open"),
        PCWSTR(file_wide.as_ptr()),
        params_ptr,
        PCWSTR::null(),
        SW_SHOWNORMAL,
    );
    handle.0 as isize > 32
}

fn open_output_folder() {
    let Some(dir) = APP.lock().ok().and_then(|guard| guard.as_ref().map(|app| app.settings.output_dir.clone())) else {
        return;
    };
    if !dir.exists() {
        let _ = std::fs::create_dir_all(&dir);
    }
    if !unsafe { shell_open(&dir.to_string_lossy(), None) } {
        log::error("打开输出文件夹失败");
    }
}

fn open_diagnostics() {
    let path = diagnostics::log_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if !path.exists() {
        let _ = std::fs::write(&path, b"");
    }
    let parameters = format!("/select,\"{}\"", path.display());
    if !unsafe { shell_open("explorer.exe", Some(&parameters)) } {
        log::error("打开诊断日志失败");
    }
}

fn show_menu(hwnd: HWND) {
    let (state, start_ok, pause_ok, start_key, pause_key) = {
        let Ok(guard) = APP.lock() else { return };
        let Some(app) = guard.as_ref() else { return };
        (
            app.state,
            app.registered_start.is_some(),
            app.registered_pause.is_some(),
            app.settings.start_stop.describe(),
            app.settings.pause_resume.describe(),
        )
    };
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let toggle_base = match state {
            RecordingState::Idle => "开始录制",
            RecordingState::Countdown => "取消倒计时",
            RecordingState::Starting => "正在启动…",
            RecordingState::Recording | RecordingState::Paused => "停止录制",
            RecordingState::Stopping => "正在保存…",
        };
        let toggle_label = format!("{toggle_base}\t{start_key}");
        let toggle_flags = if matches!(state, RecordingState::Starting | RecordingState::Stopping) {
            MF_STRING | MF_GRAYED
        } else {
            MF_STRING
        };
        let _ = AppendMenuW(menu, toggle_flags, ID_TOGGLE, PCWSTR(wide(&toggle_label).as_ptr()));

        let pause_base = match state {
            RecordingState::Paused => "继续录制",
            _ => "暂停录制",
        };
        let pause_label = format!("{pause_base}\t{pause_key}");
        let pause_flags = if matches!(state, RecordingState::Recording | RecordingState::Paused) {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        };
        let _ = AppendMenuW(menu, pause_flags, ID_PAUSE, PCWSTR(wide(&pause_label).as_ptr()));

        if !start_ok || !pause_ok {
            let msg = match (start_ok, pause_ok) {
                (false, false) => "开始与暂停热键均未注册（请在设置中更换）",
                (false, true) => "开始热键未注册（请在设置中更换）",
                (true, false) => "暂停热键未注册（请在设置中更换）",
                (true, true) => "",
            };
            if !msg.is_empty() {
                let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, PCWSTR(wide(msg).as_ptr()));
            }
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, ID_SETTINGS, PCWSTR(wide("设置…").as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, ID_OPEN_FOLDER, PCWSTR(wide("打开输出文件夹").as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, ID_OPEN_DIAG, PCWSTR(wide("打开诊断日志").as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, ID_QUIT, PCWSTR(wide("退出").as_ptr()));
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, point.x, point.y, None, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
}

fn graceful_stop_for_session() {
    let recorder = {
        let Ok(mut guard) = APP.lock() else { return };
        let Some(app) = guard.as_mut() else { return };
        let recorder = app.recorder.take();
        if recorder.is_some() {
            app.state = RecordingState::Stopping;
            app.overlay.hide();
            app.overlay_shown = false;
        }
        recorder
    };
    if let Some(recorder) = recorder {
        match recorder.stop() {
            Ok(summary) => log::info(format!("系统结束会话，已保存 {}", summary.path.display())),
            Err(err) => log::error(format!("系统结束会话时收尾失败：{err}")),
        }
    }
}

/// 睡眠前把正在录的文件收尾；恢复后告诉用户存到哪了。
fn handle_power(hwnd: HWND, event: usize) {
    if event == PBT_APMSUSPEND {
        let recorder = {
            let Ok(mut guard) = APP.lock() else { return };
            let Some(app) = guard.as_mut() else { return };
            let recorder = app.recorder.take();
            if recorder.is_some() {
                app.state = RecordingState::Stopping;
                app.overlay.hide();
                app.overlay_shown = false;
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_COUNTDOWN);
                }
            }
            recorder
        };
        if let Some(recorder) = recorder {
            match recorder.stop() {
                Ok(summary) => {
                    let file = summary
                        .path
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_else(|| summary.path.display().to_string());
                    log::info(format!("系统即将睡眠，已自动结束并保存录制：{}", summary.path.display()));
                    if let Ok(mut guard) = APP.lock() {
                        if let Some(app) = guard.as_mut() {
                            app.state = RecordingState::Idle;
                            app.suspend_note = Some(format!("睡眠前已自动保存录制：{file}"));
                        }
                    }
                }
                Err(err) => {
                    log::error(format!("睡眠前收尾录制失败：{err}"));
                    if let Ok(mut guard) = APP.lock() {
                        if let Some(app) = guard.as_mut() {
                            app.state = RecordingState::Idle;
                        }
                    }
                }
            }
            update_tray_state(hwnd, RecordingState::Idle, "RECFrame");
        }
    } else if event == PBT_APMRESUMESUSPEND || event == PBT_APMRESUMEAUTOMATIC {
        let note = APP.lock().ok().and_then(|mut guard| guard.as_mut().and_then(|app| app.suspend_note.take()));
        if let Some(note) = note {
            log::info(format!("系统已从睡眠恢复：{note}"));
            notify(hwnd, "已从睡眠恢复", &format!("{note}。需要的话重新按快捷键开始录制。"));
        }
    }
}

fn cleanup(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER_IDLE_DIAG);
        let _ = KillTimer(Some(hwnd), TIMER_RECORD_DIAG);
        let _ = KillTimer(Some(hwnd), TIMER_COUNTDOWN);
        let _ = KillTimer(Some(hwnd), TIMER_HOLD_STOP);
        let _ = KillTimer(Some(hwnd), TIMER_UPDATE);
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_START);
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_PAUSE);
        let data = tray_data(hwnd, HICON::default(), NOTIFY_ICON_DATA_FLAGS(0));
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
    }
    let recorder = APP.lock().ok().and_then(|mut guard| guard.as_mut().and_then(|app| app.recorder.take()));
    if let Some(recorder) = recorder {
        match recorder.stop() {
            Ok(summary) => log::info(format!("退出前已保存 {}", summary.path.display())),
            Err(err) => log::error(format!("退出前停止录制失败：{err}")),
        }
    }
    if let Ok(mut guard) = APP.lock() {
        *guard = None;
    }
    log::info("程序退出（用户退出或更新接管）");
    diagnostics::log("exit", None, "");
    unsafe { PostQuitMessage(0) };
}


#[cfg(test)]
mod clipboard_tests {
    use super::*;

    #[test]
    fn dropfiles_payload_has_wide_double_null_path() {
        let payload = build_dropfiles_payload(Path::new(r"C:\\Recordings\\a.mp4"));
        assert_eq!(u32::from_le_bytes(payload[0..4].try_into().unwrap()), 20);
        assert_eq!(i32::from_le_bytes(payload[16..20].try_into().unwrap()), 1);
        let units: Vec<u16> = payload[20..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(units.last(), Some(&0));
        assert_eq!(units[units.len() - 2], 0);
        let text = String::from_utf16_lossy(&units[..units.len() - 2]);
        assert!(text.ends_with("a.mp4"));
    }
}
