//! 原生 Win32 设置窗口：不引入 WebView，用系统自带的静态文本、编辑框、下拉框、复选框和单选按钮。

use std::sync::Mutex;

use recframe_core::log;
use recframe_core::settings::{
    FpsMode, KeyCombo, ResolutionMode, Settings, TargetMode, FPS_CHOICES, KEY_CHOICES,
    MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, RESOLUTION_CHOICES,
};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::UpdateWindow;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, IShellItem, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetDlgItem, GetSystemMetrics, GetWindowTextLengthW, GetWindowTextW,
    IsDialogMessageW, MessageBoxW, RegisterClassExW, SendMessageW, SetForegroundWindow, SetWindowTextW, ShowWindow,
    BM_GETCHECK, BM_SETCHECK, CB_GETCURSEL, CB_SETCURSEL, HMENU, IDC_ARROW, MB_ICONWARNING, MB_OK, MSG,
    SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_SETFONT, WNDCLASSEXW, WS_BORDER,
    WS_CAPTION, WS_CHILD, WS_EX_CLIENTEDGE, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use crate::audio;
use crate::win::{wide, Threaded};

const SETTINGS_CLASS: &str = "RecFrameSettings";

const ID_DIR_EDIT: i32 = 1001;
const ID_BROWSE: i32 = 1002;
const ID_KEY_START: i32 = 1010;
const ID_START_CTRL: i32 = 1011;
const ID_START_ALT: i32 = 1012;
const ID_START_SHIFT: i32 = 1013;
const ID_START_WIN: i32 = 1014;
const ID_KEY_PAUSE: i32 = 1020;
const ID_PAUSE_CTRL: i32 = 1021;
const ID_PAUSE_ALT: i32 = 1022;
const ID_PAUSE_SHIFT: i32 = 1023;
const ID_PAUSE_WIN: i32 = 1024;
const ID_TARGET_MOUSE: i32 = 1101;
const ID_TARGET_ASK: i32 = 1102;
const ID_TARGET_LAST: i32 = 1103;
const ID_LAST_LABEL: i32 = 1104;
const ID_COUNTDOWN: i32 = 1201;
const ID_FPS: i32 = 1301;
const ID_RESOLUTION: i32 = 1310;
const ID_CUSTOM_W: i32 = 1311;
const ID_CUSTOM_H: i32 = 1312;
const ID_SOUND_SYSTEM: i32 = 1401;
const ID_MIC: i32 = 1402;
const ID_MIC_DEVICE: i32 = 1403;
const ID_SHOW_BORDER: i32 = 1501;
const ID_RECORD_BORDER: i32 = 1502;
const ID_RECORD_BAR: i32 = 1503;
const ID_AUTOSTART: i32 = 1601;
const ID_TRIM: i32 = 1602;

struct UiState {
    owner: Threaded<HWND>,
    hwnd: Threaded<HWND>,
    current: Settings,
    mic_ids: Vec<String>,
}

static UI: Mutex<Option<UiState>> = Mutex::new(None);

pub fn is_open() -> bool {
    UI.lock().ok().map(|guard| guard.is_some()).unwrap_or(false)
}

/// 当前设置窗口的句柄；没打开时返回 None。消息循环用它来判断哪些消息该交给对话框处理。
pub fn window() -> Option<HWND> {
    UI.lock().ok().and_then(|guard| guard.as_ref().map(|state| state.hwnd.0))
}

pub fn focus() {
    if let Ok(guard) = UI.lock() {
        if let Some(state) = guard.as_ref() {
            unsafe {
                let _ = ShowWindow(state.hwnd.0, SW_SHOW);
                let _ = SetForegroundWindow(state.hwnd.0);
            }
        }
    }
}

/// 打开设置窗口；已经打开时把它提到前面。
pub fn open(owner: HWND, current: &Settings) {
    if is_open() {
        focus();
        return;
    }
    crate::diagnostics::note_event("settings-open", Some(&current.output_dir));
    let scale = unsafe {
        let dpi = GetDpiForSystem() as i32;
        (dpi.max(96) as f32) / 96.0
    };
    let s = |value: i32| -> i32 { (value as f32 * scale).round() as i32 };
    unsafe {
        let module = match GetModuleHandleW(None) {
            Ok(module) => module,
            Err(_) => return,
        };
        let class = wide(SETTINGS_CLASS);
        let cursor = windows::Win32::UI::WindowsAndMessaging::LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(settings_proc),
            hInstance: HINSTANCE(module.0),
            hCursor: cursor,
            hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH((windows::Win32::Graphics::Gdi::COLOR_BTNFACE.0 + 1) as isize as *mut core::ffi::c_void),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);
        let client_w = s(600);
        let client_h = s(600);
        let mut frame = RECT { left: 0, top: 0, right: client_w, bottom: client_h };
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let _ = windows::Win32::UI::WindowsAndMessaging::AdjustWindowRectEx(&mut frame, style, false, Default::default());
        let title = wide("RecFrame 设置");
        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let hwnd = match CreateWindowExW(
            Default::default(),
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            style,
            ((screen_w - (frame.right - frame.left)) / 2).max(0),
            ((screen_h - (frame.bottom - frame.top)) / 2).max(0),
            frame.right - frame.left,
            frame.bottom - frame.top,
            Some(owner),
            None,
            Some(HINSTANCE(module.0)),
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(err) => {
                log::error(format!("创建设置窗口失败：{err}"));
                return;
            }
        };

        let font = crate::targets::scaled_font((scale * 96.0) as i32, 9, 400);
        let font_bold = crate::targets::scaled_font((scale * 96.0) as i32, 9, 700);
        let instance = Some(HINSTANCE(module.0));
        let mut add = |class: &str, text: &str, ex: windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE, st: windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE, x: i32, y: i32, w: i32, h: i32, id: i32, use_bold: bool| -> HWND {
            let class_w = wide(class);
            let text_w = wide(text);
            let control = CreateWindowExW(
                ex,
                PCWSTR(class_w.as_ptr()),
                PCWSTR(text_w.as_ptr()),
                st,
                s(x),
                s(y),
                s(w),
                s(h),
                Some(hwnd),
                Some(HMENU(id as usize as *mut core::ffi::c_void)),
                instance,
                None,
            )
            .unwrap_or_default();
            SendMessageW(
                control,
                WM_SETFONT,
                Some(WPARAM(if use_bold { font_bold.0 } else { font.0 } as usize)),
                Some(LPARAM(0)),
            );
            control
        };
        let group = |text: &str, y: i32, add: &mut dyn FnMut(&str, &str, windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE, windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE, i32, i32, i32, i32, i32, bool) -> HWND| {
            add("STATIC", text, Default::default(), WS_CHILD | WS_VISIBLE, 24, y, 540, 20, 0, true)
        };
        let label = |text: &str, x: i32, y: i32, w: i32, add: &mut dyn FnMut(&str, &str, windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE, windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE, i32, i32, i32, i32, i32, bool) -> HWND| {
            add("STATIC", text, Default::default(), WS_CHILD | WS_VISIBLE, x, y, w, 20, 0, false)
        };
        let note = |text: &str, y: i32, add: &mut dyn FnMut(&str, &str, windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE, windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE, i32, i32, i32, i32, i32, bool) -> HWND| {
            add("STATIC", text, Default::default(), WS_CHILD | WS_VISIBLE, 24, y, 548, 20, 0, false)
        };
        let checkbox_style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(windows::Win32::UI::WindowsAndMessaging::BS_AUTOCHECKBOX as u32);
        let radio_style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(windows::Win32::UI::WindowsAndMessaging::BS_AUTORADIOBUTTON as u32);
        let combo_style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | windows::Win32::UI::WindowsAndMessaging::WS_VSCROLL | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(windows::Win32::UI::WindowsAndMessaging::CBS_DROPDOWNLIST as u32);
        let edit_style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER;

        // 保存位置
        group("保存位置", 10, &mut add);
        label("保存目录", 24, 36, 76, &mut add);
        add("EDIT", &current.output_dir.to_string_lossy(), WS_EX_CLIENTEDGE, edit_style, 106, 34, 340, 24, ID_DIR_EDIT, false);
        add("BUTTON", "浏览…", Default::default(), WS_CHILD | WS_VISIBLE | WS_TABSTOP, 454, 33, 110, 26, ID_BROWSE, false);
        note("成片存到这里，临时文件单独放在其下的 Cache 文件夹；默认 C:\\Recording。", 60, &mut add);

        // 快捷键
        group("快捷键", 86, &mut add);
        label("开始 / 结束", 24, 114, 86, &mut add);
        let key_combo = add("COMBOBOX", "", Default::default(), combo_style, 112, 110, 100, 200, ID_KEY_START, false);
        for (_, name) in KEY_CHOICES {
            add_combo_item(key_combo, name);
        }
        for (index, (id, text)) in [(ID_START_CTRL, "Ctrl"), (ID_START_ALT, "Alt"), (ID_START_SHIFT, "Shift"), (ID_START_WIN, "Win")].iter().enumerate() {
            add("BUTTON", text, Default::default(), checkbox_style, 228 + index as i32 * 62, 112, 60, 22, *id, false);
        }
        label("暂停 / 继续", 24, 140, 86, &mut add);
        let pause_combo = add("COMBOBOX", "", Default::default(), combo_style, 112, 136, 100, 200, ID_KEY_PAUSE, false);
        for (_, name) in KEY_CHOICES {
            add_combo_item(pause_combo, name);
        }
        for (index, (id, text)) in [(ID_PAUSE_CTRL, "Ctrl"), (ID_PAUSE_ALT, "Alt"), (ID_PAUSE_SHIFT, "Shift"), (ID_PAUSE_WIN, "Win")].iter().enumerate() {
            add("BUTTON", text, Default::default(), checkbox_style, 228 + index as i32 * 62, 138, 60, 22, *id, false);
        }
        note("被占用时会提示未注册，需要换一个组合；两组快捷键不能相同。", 162, &mut add);

        // 目标
        group("录制目标", 188, &mut add);
        add("BUTTON", "鼠标所在的显示器", Default::default(), radio_style, 24, 212, 140, 22, ID_TARGET_MOUSE, false);
        add("BUTTON", "每次询问", Default::default(), radio_style, 178, 212, 96, 22, ID_TARGET_ASK, false);
        add("BUTTON", "沿用上次目标", Default::default(), radio_style, 288, 212, 128, 22, ID_TARGET_LAST, false);
        let last_text = match current.last_target {
            Some(saved) => format!("上次目标：{}", saved.describe()),
            None => "上次目标：还没有记录".to_string(),
        };
        add("STATIC", &last_text, Default::default(), WS_CHILD | WS_VISIBLE, 24, 238, 540, 20, ID_LAST_LABEL, false);

        // 倒计时与画面
        group("倒计时与画面", 264, &mut add);
        label("开始前倒计时", 24, 292, 100, &mut add);
        let countdown_combo = add("COMBOBOX", "", Default::default(), combo_style, 128, 288, 100, 200, ID_COUNTDOWN, false);
        for name in ["关闭", "3 秒", "5 秒"] {
            add_combo_item(countdown_combo, name);
        }
        label("帧率", 256, 292, 40, &mut add);
        let fps_combo = add("COMBOBOX", "", Default::default(), combo_style, 300, 288, 180, 200, ID_FPS, false);
        for fps in FPS_CHOICES {
            add_combo_item(fps_combo, &format!("{fps} FPS"));
        }
        add_combo_item(fps_combo, "跟随显示器刷新率");
        label("分辨率", 24, 320, 80, &mut add);
        let res_combo = add("COMBOBOX", "", Default::default(), combo_style, 128, 316, 160, 200, ID_RESOLUTION, false);
        add_combo_item(res_combo, "原生分辨率");
        for height in RESOLUTION_CHOICES {
            add_combo_item(res_combo, &format!("{height}p"));
        }
        add_combo_item(res_combo, "自定义（上限）");
        label("自定义宽", 306, 320, 62, &mut add);
        add("EDIT", "", WS_EX_CLIENTEDGE, edit_style, 372, 316, 64, 24, ID_CUSTOM_W, false);
        label("高", 448, 320, 20, &mut add);
        add("EDIT", "", WS_EX_CLIENTEDGE, edit_style, 472, 316, 64, 24, ID_CUSTOM_H, false);
        note("超过上限时等比缩小，宽高取偶数；帧率是请求值，实际结果以录制完成为准。", 344, &mut add);

        // 声音
        let mics = audio::microphones();
        group("声音", 370, &mut add);
        add("BUTTON", "系统声音", Default::default(), checkbox_style, 24, 394, 110, 22, ID_SOUND_SYSTEM, false);
        add("BUTTON", "麦克风", Default::default(), checkbox_style, 150, 394, 88, 22, ID_MIC, false);
        label("设备", 250, 396, 36, &mut add);
        let mic_combo = add("COMBOBOX", "", Default::default(), combo_style, 296, 392, 280, 240, ID_MIC_DEVICE, false);
        add_combo_item(mic_combo, "系统默认麦克风");
        let mut mic_ids = vec![String::new()];
        for device in &mics {
            add_combo_item(mic_combo, &device.name);
            mic_ids.push(device.id.clone());
        }
        note("系统声音默认开启，麦克风默认关闭；麦克风设备在打开麦克风时生效。", 420, &mut add);

        // 录制边框
        group("录制边框", 446, &mut add);
        add("BUTTON", "显示录制边框", Default::default(), checkbox_style, 24, 470, 140, 22, ID_SHOW_BORDER, false);
        add("BUTTON", "把边框录入视频", Default::default(), checkbox_style, 186, 470, 160, 22, ID_RECORD_BORDER, false);
        add("BUTTON", "把控制条录入视频", Default::default(), checkbox_style, 370, 470, 180, 22, ID_RECORD_BAR, false);
        note("默认都不录入视频；用 WDA_EXCLUDEFROMCAPTURE 排除，排除失败时自动隐藏。", 496, &mut add);

        // 启动与资源
        group("启动与资源", 522, &mut add);
        add("BUTTON", "登录 Windows 后自动启动", Default::default(), checkbox_style, 24, 546, 200, 22, ID_AUTOSTART, false);
        add("BUTTON", "修剪 RecFrame 闲置内存", Default::default(), checkbox_style, 250, 546, 210, 22, ID_TRIM, false);
        note("修剪默认关闭，只处理 RecFrame 自己的进程，在录制与文件收尾完成后运行。", 572, &mut add);

        add("BUTTON", "保存", Default::default(), WS_CHILD | WS_VISIBLE | WS_TABSTOP | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(windows::Win32::UI::WindowsAndMessaging::BS_DEFPUSHBUTTON as u32), 366, 598, 96, 30, 1, false);
        add("BUTTON", "取消", Default::default(), WS_CHILD | WS_VISIBLE | WS_TABSTOP, 472, 598, 96, 30, 2, false);

        // 调整窗口高度以容纳最后的按钮
        let client_h = s(640);
        let mut frame2 = RECT { left: 0, top: 0, right: client_w, bottom: client_h };
        let _ = windows::Win32::UI::WindowsAndMessaging::AdjustWindowRectEx(&mut frame2, style, false, Default::default());
        let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
            hwnd,
            None,
            0,
            0,
            frame2.right - frame2.left,
            frame2.bottom - frame2.top,
            windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE | windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER,
        );

        // 填入当前值
        if let Ok(mut guard) = UI.lock() {
            *guard = Some(UiState { owner: Threaded(owner), hwnd: Threaded(hwnd), current: current.clone(), mic_ids });
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);
        let _ = SetForegroundWindow(hwnd);
        populate(hwnd, current);
    }
}

unsafe fn add_combo_item(combo: HWND, text: &str) {
    let wide = wide(text);
    SendMessageW(
        combo,
        windows::Win32::UI::WindowsAndMessaging::CB_ADDSTRING,
        Some(WPARAM(0)),
        Some(LPARAM(wide.as_ptr() as isize)),
    );
}

unsafe fn populate(hwnd: HWND, settings: &Settings) {
    let _ = hwnd;
    set_combo(hwnd, ID_KEY_START, key_index(settings.start_stop.key) as i32);
    set_combo(hwnd, ID_KEY_PAUSE, key_index(settings.pause_resume.key) as i32);
    set_check(hwnd, ID_START_CTRL, settings.start_stop.modifiers & MOD_CONTROL != 0);
    set_check(hwnd, ID_START_ALT, settings.start_stop.modifiers & MOD_ALT != 0);
    set_check(hwnd, ID_START_SHIFT, settings.start_stop.modifiers & MOD_SHIFT != 0);
    set_check(hwnd, ID_START_WIN, settings.start_stop.modifiers & MOD_WIN != 0);
    set_check(hwnd, ID_PAUSE_CTRL, settings.pause_resume.modifiers & MOD_CONTROL != 0);
    set_check(hwnd, ID_PAUSE_ALT, settings.pause_resume.modifiers & MOD_ALT != 0);
    set_check(hwnd, ID_PAUSE_SHIFT, settings.pause_resume.modifiers & MOD_SHIFT != 0);
    set_check(hwnd, ID_PAUSE_WIN, settings.pause_resume.modifiers & MOD_WIN != 0);

    let target_id = match settings.target {
        TargetMode::Mouse => ID_TARGET_MOUSE,
        TargetMode::Ask => ID_TARGET_ASK,
        TargetMode::Last => ID_TARGET_LAST,
    };
    set_check(hwnd, target_id, true);

    let countdown_index = match settings.countdown_seconds {
        3 => 1,
        5 => 2,
        _ => 0,
    };
    set_combo(hwnd, ID_COUNTDOWN, countdown_index);

    let fps_index = match settings.fps {
        FpsMode::Fixed(30) => 0,
        FpsMode::Fixed(60) => 1,
        FpsMode::Fixed(120) => 2,
        FpsMode::Fixed(240) => 3,
        FpsMode::FollowRefresh => 4,
        FpsMode::Fixed(_) => 1,
    };
    set_combo(hwnd, ID_FPS, fps_index);

    let (res_index, custom_w, custom_h) = match settings.resolution {
        ResolutionMode::Native => (0, 1920, 1080),
        ResolutionMode::Height(720) => (1, 1920, 1080),
        ResolutionMode::Height(1080) => (2, 1920, 1080),
        ResolutionMode::Height(1440) => (3, 1920, 1080),
        ResolutionMode::Height(2160) => (4, 1920, 1080),
        ResolutionMode::Height(_) => (0, 1920, 1080),
        ResolutionMode::Custom { max_width, max_height } => (5, max_width, max_height),
    };
    set_combo(hwnd, ID_RESOLUTION, res_index);
    set_edit(hwnd, ID_CUSTOM_W, &custom_w.to_string());
    set_edit(hwnd, ID_CUSTOM_H, &custom_h.to_string());

    set_check(hwnd, ID_SOUND_SYSTEM, settings.record_system_audio);
    set_check(hwnd, ID_MIC, settings.record_microphone);
    let mic_index = UI
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().and_then(|state| state.mic_ids.iter().position(|id| *id == settings.mic_device)))
        .unwrap_or(0);
    set_combo(hwnd, ID_MIC_DEVICE, mic_index as i32);
    set_check(hwnd, ID_SHOW_BORDER, settings.show_border);
    set_check(hwnd, ID_RECORD_BORDER, settings.record_border);
    set_check(hwnd, ID_RECORD_BAR, settings.record_control_bar);
    set_check(hwnd, ID_AUTOSTART, settings.autostart);
    set_check(hwnd, ID_TRIM, settings.trim_memory);
}

fn key_index(key: u32) -> usize {
    KEY_CHOICES.iter().position(|(code, _)| *code == key).unwrap_or(0)
}

unsafe fn set_combo(hwnd: HWND, id: i32, index: i32) {
    if let Ok(control) = GetDlgItem(Some(hwnd), id) {
        SendMessageW(control, CB_SETCURSEL, Some(WPARAM(index.max(0) as usize)), Some(LPARAM(0)));
    }
}

unsafe fn set_check(hwnd: HWND, id: i32, value: bool) {
    if let Ok(control) = GetDlgItem(Some(hwnd), id) {
        SendMessageW(
            control,
            BM_SETCHECK,
            Some(WPARAM(if value { 1 } else { 0 })),
            Some(LPARAM(0)),
        );
    }
}

unsafe fn set_edit(hwnd: HWND, id: i32, text: &str) {
    if let Ok(control) = GetDlgItem(Some(hwnd), id) {
        let text = wide(text);
        let _ = SetWindowTextW(control, PCWSTR(text.as_ptr()));
    }
}

unsafe fn get_text(hwnd: HWND, id: i32) -> String {
    let Ok(control) = GetDlgItem(Some(hwnd), id) else {
        return String::new();
    };
    let length = GetWindowTextLengthW(control);
    if length <= 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; length as usize + 1];
    let copied = GetWindowTextW(control, &mut buffer) as usize;
    String::from_utf16_lossy(&buffer[..copied]).trim().to_string()
}

unsafe fn get_check(hwnd: HWND, id: i32) -> bool {
    GetDlgItem(Some(hwnd), id)
        .ok()
        .map(|control| SendMessageW(control, BM_GETCHECK, Some(WPARAM(0)), Some(LPARAM(0))).0 == 1)
        .unwrap_or(false)
}

unsafe fn get_combo(hwnd: HWND, id: i32) -> i32 {
    GetDlgItem(Some(hwnd), id)
        .ok()
        .map(|control| SendMessageW(control, CB_GETCURSEL, Some(WPARAM(0)), Some(LPARAM(0))).0 as i32)
        .unwrap_or(0)
}

fn combo_modifiers(hwnd: HWND, ctrl: i32, alt: i32, shift: i32, win: i32) -> u32 {
    unsafe {
        let mut mods = 0u32;
        if get_check(hwnd, ctrl) {
            mods |= MOD_CONTROL;
        }
        if get_check(hwnd, alt) {
            mods |= MOD_ALT;
        }
        if get_check(hwnd, shift) {
            mods |= MOD_SHIFT;
        }
        if get_check(hwnd, win) {
            mods |= MOD_WIN;
        }
        mods
    }
}

/// 从控件里读出一份设置并做基本校验；失败时返回给用户看的说明。
unsafe fn collect(hwnd: HWND, current: &Settings) -> Result<Settings, String> {
    let output_dir = get_text(hwnd, ID_DIR_EDIT);
    if output_dir.is_empty() {
        return Err("保存目录不能为空。".to_string());
    }
    let output_dir = std::path::PathBuf::from(output_dir);
    if let Err(err) = crate::recorder::probe_writable(&output_dir) {
        return Err(format!("保存目录不可写：{err}"));
    }

    let start_key_index = get_combo(hwnd, ID_KEY_START).clamp(0, KEY_CHOICES.len() as i32 - 1) as usize;
    let pause_key_index = get_combo(hwnd, ID_KEY_PAUSE).clamp(0, KEY_CHOICES.len() as i32 - 1) as usize;
    let start_stop = KeyCombo::new(
        combo_modifiers(hwnd, ID_START_CTRL, ID_START_ALT, ID_START_SHIFT, ID_START_WIN),
        KEY_CHOICES[start_key_index].0,
    );
    let pause_resume = KeyCombo::new(
        combo_modifiers(hwnd, ID_PAUSE_CTRL, ID_PAUSE_ALT, ID_PAUSE_SHIFT, ID_PAUSE_WIN),
        KEY_CHOICES[pause_key_index].0,
    );
    if start_stop == pause_resume {
        return Err(format!(
            "开始/结束和暂停/继续不能是同一个组合（{}）。",
            start_stop.describe()
        ));
    }

    let target = if get_check(hwnd, ID_TARGET_ASK) {
        TargetMode::Ask
    } else if get_check(hwnd, ID_TARGET_LAST) {
        TargetMode::Last
    } else {
        TargetMode::Mouse
    };

    let countdown_seconds = match get_combo(hwnd, ID_COUNTDOWN) {
        1 => 3,
        2 => 5,
        _ => 0,
    };
    let fps = match get_combo(hwnd, ID_FPS) {
        0 => FpsMode::Fixed(30),
        2 => FpsMode::Fixed(120),
        3 => FpsMode::Fixed(240),
        4 => FpsMode::FollowRefresh,
        _ => FpsMode::Fixed(60),
    };
    let resolution = match get_combo(hwnd, ID_RESOLUTION) {
        1 => ResolutionMode::Height(720),
        2 => ResolutionMode::Height(1080),
        3 => ResolutionMode::Height(1440),
        4 => ResolutionMode::Height(2160),
        5 => {
            let w = get_text(hwnd, ID_CUSTOM_W).parse::<u32>().map_err(|_| "自定义宽度要填 320 到 16384 的整数。".to_string())?;
            let h = get_text(hwnd, ID_CUSTOM_H).parse::<u32>().map_err(|_| "自定义高度要填 240 到 16384 的整数。".to_string())?;
            if !(320..=16384).contains(&w) || !(240..=16384).contains(&h) {
                return Err("自定义宽高要在 320×240 到 16384×16384 之间。".to_string());
            }
            ResolutionMode::Custom { max_width: w, max_height: h }
        }
        _ => ResolutionMode::Native,
    };

    let mic_index = get_combo(hwnd, ID_MIC_DEVICE).max(0) as usize;
    let mic_device = UI
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().and_then(|state| state.mic_ids.get(mic_index).cloned()))
        .unwrap_or_default();

    let mut settings = Settings {
        output_dir,
        fps,
        resolution,
        record_system_audio: get_check(hwnd, ID_SOUND_SYSTEM),
        record_microphone: get_check(hwnd, ID_MIC),
        mic_device,
        target,
        last_target: current.last_target,
        countdown_seconds,
        start_stop,
        pause_resume,
        show_border: get_check(hwnd, ID_SHOW_BORDER),
        record_border: get_check(hwnd, ID_RECORD_BORDER),
        record_control_bar: get_check(hwnd, ID_RECORD_BAR),
        trim_memory: get_check(hwnd, ID_TRIM),
        autostart: get_check(hwnd, ID_AUTOSTART),
    };
    settings.normalize();
    Ok(settings)
}

unsafe fn save(hwnd: HWND) {
    let Some(current) = UI.lock().ok().and_then(|guard| guard.as_ref().map(|state| state.current.clone())) else {
        return;
    };
    let settings = match collect(hwnd, &current) {
        Ok(settings) => settings,
        Err(message) => {
            show_error(hwnd, "还不能保存", &message);
            return;
        }
    };
    match crate::tray::apply_ui_settings(settings.clone()) {
        Ok(()) => {
            crate::diagnostics::note_event("settings-saved", Some(&settings.output_dir));
            log::info("设置已保存并生效");
            close(hwnd);
        }
        Err(message) => show_error(hwnd, "设置没有保存", &message),
    }
}

unsafe fn show_error(hwnd: HWND, title: &str, message: &str) {
    let text = wide(message);
    let caption = wide(title);
    let _ = MessageBoxW(Some(hwnd), PCWSTR(text.as_ptr()), PCWSTR(caption.as_ptr()), MB_OK | MB_ICONWARNING);
}

unsafe fn browse(hwnd: HWND) {
    let result: windows::core::Result<IFileOpenDialog> =
        CoCreateInstance(&FileOpenDialog, None::<&windows::core::IUnknown>, CLSCTX_ALL);
    let Ok(dialog) = result else {
        return;
    };
    if let Ok(options) = dialog.GetOptions() {
        let _ = dialog.SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST);
    }
    if dialog.Show(Some(hwnd)).is_err() {
        return;
    }
    if let Ok(item) = dialog.GetResult() {
        let item: IShellItem = item;
        if let Ok(name) = item.GetDisplayName(SIGDN_FILESYSPATH) {
            if !name.0.is_null() {
                if let Ok(text) = name.to_string() {
                    let wide_text = wide(&text);
                    if let Ok(edit) = GetDlgItem(Some(hwnd), ID_DIR_EDIT) {
                        let _ = SetWindowTextW(edit, PCWSTR(wide_text.as_ptr()));
                    }
                }
                CoTaskMemFree(Some(name.0 as *const core::ffi::c_void));
            }
        }
    }
}

unsafe fn close(hwnd: HWND) {
    let _ = DestroyWindow(hwnd);
}

unsafe extern "system" fn settings_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            match id {
                1 => {
                    save(hwnd);
                    return LRESULT(0);
                }
                2 => {
                    close(hwnd);
                    return LRESULT(0);
                }
                ID_BROWSE => {
                    browse(hwnd);
                    return LRESULT(0);
                }
                _ => {}
            }
        }
        WM_CLOSE => {
            close(hwnd);
            return LRESULT(0);
        }
        WM_DESTROY => {
            if let Ok(mut guard) = UI.lock() {
                if let Some(state) = guard.take() {
                    let _ = state.owner.0;
                }
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, message, wparam, lparam)
}

/// 消息循环里用于 Tab 和 Esc 的处理；主循环统一调用。
pub fn dispatch_dialog_message(hwnd: HWND, message: &MSG) -> bool {
    unsafe { IsDialogMessageW(hwnd, message).as_bool() }
}
