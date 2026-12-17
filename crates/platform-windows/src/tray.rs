//! 托盘常驻：隐藏窗口、图标、右键菜单和 PrtSc 热键。

use std::process::Command;
use std::sync::Mutex;
use std::thread;

use recframe_core::error::{Error, Result};
use recframe_core::log;
use recframe_core::settings::Settings;
use recframe_core::state::RecordingState;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::{
    NOTIFYICONDATAW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFY_ICON_DATA_FLAGS, Shell_NotifyIconW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, DispatchMessageW,
    GetCursorPos, GetMessageW, HWND_MESSAGE, IDI_APPLICATION, LoadIconW, MF_STRING, MSG, PostMessageW,
    PostQuitMessage, RegisterClassExW, SetForegroundWindow, TrackPopupMenu, TranslateMessage, WM_APP, WM_COMMAND,
    WM_CONTEXTMENU, WM_DESTROY, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_NULL, WM_RBUTTONUP, WNDCLASSEXW,
    WS_EX_TOOLWINDOW, WS_POPUP, TPM_RIGHTBUTTON,
};

use crate::recorder::{self, Recorder};
use crate::win::{fail, wide, Threaded};

const CLASS_NAME: &str = "RecFrameTrayWindow";
const TRAY_ID: u32 = 1;
const WM_TRAY: u32 = WM_APP + 1;
const WM_RECORDER_STARTED: u32 = WM_APP + 2;
const WM_RECORDER_STOPPED: u32 = WM_APP + 3;
const HOTKEY_TOGGLE: i32 = 1;
const ID_TOGGLE: usize = 1001;
const ID_OPEN_FOLDER: usize = 1002;
const ID_QUIT: usize = 1003;

struct App {
    settings: Settings,
    state: RecordingState,
    recorder: Option<Recorder>,
}

#[derive(Default)]
struct HandOff {
    recorder: Option<Recorder>,
    note: String,
}

static APP: Mutex<Option<App>> = Mutex::new(None);
static HANDOFF: Mutex<HandOff> = Mutex::new(HandOff { recorder: None, note: String::new() });

/// 托盘常驻，直到用户退出。
pub fn run(settings: Settings) -> Result<()> {
    let Some(_instance) = single_instance()? else {
        log::info("已经有一个 RecFrame 在运行，这次启动退出");
        return Ok(());
    };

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

        let combo = settings.start_stop;
        RegisterHotKey(Some(hwnd), HOTKEY_TOGGLE, HOT_KEY_MODIFIERS(combo.modifiers), combo.key)
            .map_err(fail("注册热键"))?;
        log::info(format!("已注册热键：{}", combo.describe()));

        let data = tray_data(hwnd, NOTIFY_ICON_DATA_FLAGS(NIF_ICON.0 | NIF_MESSAGE.0 | NIF_TIP.0));
        Shell_NotifyIconW(NIM_ADD, &data).ok().map_err(fail("添加托盘图标"))?;

        if let Ok(mut guard) = APP.lock() {
            *guard = Some(App { settings, state: RecordingState::Idle, recorder: None });
        }

        let mut message = MSG::default();
        loop {
            let code = GetMessageW(&mut message, None, 0, 0);
            if code.0 <= 0 {
                break;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

fn single_instance() -> Result<Option<HANDLE>> {
    let name = wide("Local\\RecFrameTray");
    let handle = unsafe { CreateMutexW(None, true, PCWSTR(name.as_ptr())) }.map_err(fail("创建单实例互斥量"))?;
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { CloseHandle(handle) }.map_err(fail("关闭互斥量"))?;
        return Ok(None);
    }
    Ok(Some(handle))
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_HOTKEY => {
            toggle(hwnd);
            LRESULT(0)
        }
        WM_TRAY => {
            let event = lparam.0 as u32;
            if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                show_menu(hwnd);
            } else if event == WM_LBUTTONDBLCLK {
                toggle(hwnd);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            match wparam.0 & 0xFFFF {
                ID_TOGGLE => toggle(hwnd),
                ID_OPEN_FOLDER => open_output_folder(),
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
        WM_DESTROY => {
            cleanup(hwnd);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn post(target: Threaded<HWND>, message: u32, ok: bool) {
    let _ = unsafe { PostMessageW(Some(target.0), message, WPARAM(usize::from(ok)), LPARAM(0)) };
}

fn toggle(hwnd: HWND) {
    let Ok(mut guard) = APP.lock() else {
        return;
    };
    let Some(app) = guard.as_mut() else {
        return;
    };
    match app.state {
        RecordingState::Idle => {
            app.state = RecordingState::Starting;
            let settings = app.settings.clone();
            let target = Threaded(hwnd);
            thread::spawn(move || match recorder::start(&settings) {
                Ok(recorder) => {
                    if let Ok(mut handoff) = HANDOFF.lock() {
                        handoff.recorder = Some(recorder);
                    }
                    post(target, WM_RECORDER_STARTED, true);
                }
                Err(err) => {
                    log::error(format!("启动录制失败：{err}"));
                    if let Ok(mut handoff) = HANDOFF.lock() {
                        handoff.note = err.to_string();
                    }
                    post(target, WM_RECORDER_STARTED, false);
                }
            });
        }
        RecordingState::Recording => {
            let Some(recorder) = app.recorder.take() else {
                app.state = RecordingState::Idle;
                return;
            };
            app.state = RecordingState::Stopping;
            let target = Threaded(hwnd);
            thread::spawn(move || match recorder.stop() {
                Ok(summary) => {
                    log::info(format!("已保存 {}", summary.path.display()));
                    if let Ok(mut handoff) = HANDOFF.lock() {
                        handoff.note = summary.path.display().to_string();
                    }
                    post(target, WM_RECORDER_STOPPED, true);
                }
                Err(err) => {
                    log::error(format!("停止录制失败：{err}"));
                    if let Ok(mut handoff) = HANDOFF.lock() {
                        handoff.note = err.to_string();
                    }
                    post(target, WM_RECORDER_STOPPED, false);
                }
            });
        }
        RecordingState::Starting | RecordingState::Stopping => {}
    }
}

fn started(hwnd: HWND, ok: bool) {
    let Ok(mut handoff) = HANDOFF.lock() else {
        return;
    };
    let Ok(mut guard) = APP.lock() else {
        return;
    };
    let Some(app) = guard.as_mut() else {
        return;
    };
    if ok {
        app.recorder = handoff.recorder.take();
        app.state = RecordingState::Recording;
        set_tip(hwnd, "RecFrame · 正在录制");
        notify(hwnd, "开始录制", "再按一次 PrtSc 结束");
    } else {
        app.state = RecordingState::Idle;
        notify(hwnd, "启动失败", &handoff.note);
    }
}

fn stopped(hwnd: HWND, ok: bool) {
    let Ok(handoff) = HANDOFF.lock() else {
        return;
    };
    let Ok(mut guard) = APP.lock() else {
        return;
    };
    let Some(app) = guard.as_mut() else {
        return;
    };
    app.state = RecordingState::Idle;
    set_tip(hwnd, "RecFrame");
    if ok {
        notify(hwnd, "已保存", &handoff.note);
    } else {
        notify(hwnd, "停止失败", &handoff.note);
    }
}

fn cleanup(hwnd: HWND) {
    let _ = unsafe { UnregisterHotKey(Some(hwnd), HOTKEY_TOGGLE) };
    let data = tray_data(hwnd, NOTIFY_ICON_DATA_FLAGS(0));
    unsafe { let _ = Shell_NotifyIconW(NIM_DELETE, &data); }
    if let Ok(mut guard) = APP.lock() {
        if let Some(app) = guard.as_mut() {
            if let Some(recorder) = app.recorder.take() {
                match recorder.stop() {
                    Ok(summary) => log::info(format!("退出前已保存 {}", summary.path.display())),
                    Err(err) => log::error(format!("退出前停止录制失败：{err}")),
                }
            }
        }
    }
}

fn show_menu(hwnd: HWND) {
    let recording = APP
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|app| app.state == RecordingState::Recording))
        .unwrap_or(false);
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let label = wide(if recording { "停止录制" } else { "开始录制" });
        let folder = wide("打开输出文件夹");
        let quit = wide("退出");
        let _ = AppendMenuW(menu, MF_STRING, ID_TOGGLE, PCWSTR(label.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, ID_OPEN_FOLDER, PCWSTR(folder.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, ID_QUIT, PCWSTR(quit.as_ptr()));
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, point.x, point.y, None, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
}

fn open_output_folder() {
    let Some(dir) = APP.lock().ok().and_then(|guard| guard.as_ref().map(|app| app.settings.output_dir.clone())) else {
        return;
    };
    if !dir.exists() {
        let _ = std::fs::create_dir_all(&dir);
    }
    if let Err(err) = Command::new("explorer.exe").arg(&dir).spawn() {
        log::error(format!("打开输出文件夹失败：{err}"));
    }
}

fn tray_data(hwnd: HWND, flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW {
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = TRAY_ID;
    data.uFlags = flags;
    data.uCallbackMessage = WM_TRAY;
    data.hIcon = unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default();
    copy_wide(&mut data.szTip, "RecFrame");
    data
}

fn set_tip(hwnd: HWND, tip: &str) {
    let mut data = tray_data(hwnd, NOTIFY_ICON_DATA_FLAGS(NIF_TIP.0));
    copy_wide(&mut data.szTip, tip);
    unsafe { let _ = Shell_NotifyIconW(NIM_MODIFY, &data); }
}

fn notify(hwnd: HWND, title: &str, text: &str) {
    let mut data = tray_data(hwnd, NOTIFY_ICON_DATA_FLAGS(NIF_INFO.0));
    copy_wide(&mut data.szInfoTitle, title);
    copy_wide(&mut data.szInfo, text);
    data.dwInfoFlags = NIIF_INFO;
    unsafe { let _ = Shell_NotifyIconW(NIM_MODIFY, &data); }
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