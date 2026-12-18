//! 原生 Win32 现代化设置窗口：暖纸浅色双缓冲画布、左侧分栏、圆角卡片、自绘开关与即时预览。

use std::ffi::c_void;
use std::sync::Mutex;

use recframe_core::log;
use recframe_core::settings::{
    BitrateMode, FpsMode, KeyCombo, ResolutionMode, Settings, TargetMode, BITRATE_CHOICES, FPS_CHOICES, KEY_CHOICES,
    MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, RESOLUTION_CHOICES,
};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, InvalidateRect, SetBkColor, SetTextColor, UpdateWindow,
    DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER, HBRUSH, HDC, HFONT, HGDIOBJ, PAINTSTRUCT,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED};
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, IsWindowEnabled, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, IShellItem, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS,
    SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, GetClientRect, GetDlgItem, GetSystemMetrics,
    GetWindowTextLengthW, GetWindowTextW, IsDialogMessageW, LoadCursorW, MessageBoxW, RegisterClassExW,
    SendMessageW, SetCursor, SetForegroundWindow, SetWindowPos, SetWindowTextW, ShowWindow, BS_OWNERDRAW,
    CBN_SELCHANGE, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, DC_HASDEFID, DM_GETDEFID, DM_SETDEFID, EN_KILLFOCUS,
    EN_SETFOCUS, ES_AUTOHSCROLL, HICON, HMENU, IDC_ARROW, IDC_HAND, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MSG,
    SM_CXICON, SM_CXSMICON, SWP_NOZORDER, SW_HIDE, SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_COMMAND,
    WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_PAINT,
    WM_SETCURSOR, WM_SETFONT, WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
    WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

use crate::audio;
use crate::recorder;
use crate::sound::{self, Cue};
use crate::ui::{self, ButtonStyle, DibCanvas, GlyphKind};
use crate::win::wide;

const SETTINGS_CLASS: &str = "RecFrameSettings";
const WM_MOUSELEAVE: u32 = 0x02A3;

const WIN_W: i32 = 720;
const WIN_H: i32 = 548;
const SIDEBAR_W: i32 = 176;

const ID_NAV_GENERAL: i32 = 2000;
const ID_NAV_HOTKEY: i32 = 2001;
const ID_NAV_MEDIA: i32 = 2002;
const ID_NAV_OVERLAY: i32 = 2003;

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
const ID_COUNTDOWN: i32 = 1201;
const ID_FPS: i32 = 1301;
const ID_RESOLUTION: i32 = 1310;
const ID_CUSTOM_W: i32 = 1311;
const ID_CUSTOM_H: i32 = 1312;
const ID_BITRATE: i32 = 1320;
const ID_CUSTOM_BITRATE: i32 = 1321;
const ID_RECORD_CURSOR: i32 = 1330;
const ID_SOUND_SYSTEM: i32 = 1401;
const ID_MIC: i32 = 1402;
const ID_MIC_DEVICE: i32 = 1403;
const ID_SHOW_BORDER: i32 = 1501;
const ID_RECORD_BORDER: i32 = 1502;
const ID_RECORD_BAR: i32 = 1503;
const ID_SOUND_EFFECTS: i32 = 1504;
const ID_TEST_SOUND: i32 = 1505;
const ID_AUTOSTART: i32 = 1601;
const ID_TRIM: i32 = 1602;
const ID_AUTO_CLEAN: i32 = 1603;
const ID_CLEAN_CACHE_NOW: i32 = 1604;

#[derive(Clone)]
struct DraftState {
    target: TargetMode,
    start_mods: u32,
    pause_mods: u32,
    record_cursor: bool,
    record_system_audio: bool,
    record_microphone: bool,
    show_border: bool,
    record_border: bool,
    record_control_bar: bool,
    sound_effects: bool,
    trim_memory: bool,
    auto_clean_cache: bool,
    autostart: bool,
    last_target_text: String,
}

impl DraftState {
    fn from_settings(s: &Settings) -> Self {
        let last_target_text = match s.last_target {
            Some(saved) => format!("上次目标：{}", saved.describe()),
            None => "上次目标：还没有记录".to_string(),
        };
        Self {
            target: s.target,
            start_mods: s.start_stop.modifiers & (MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_WIN),
            pause_mods: s.pause_resume.modifiers & (MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_WIN),
            record_cursor: s.record_cursor,
            record_system_audio: s.record_system_audio,
            record_microphone: s.record_microphone,
            show_border: s.show_border,
            record_border: s.record_border,
            record_control_bar: s.record_control_bar,
            sound_effects: s.sound_effects,
            trim_memory: s.trim_memory,
            auto_clean_cache: s.auto_clean_cache,
            autostart: s.autostart,
            last_target_text,
        }
    }
}

struct Resources {
    font_brand: HFONT,
    font_page_title: HFONT,
    font_card_title: HFONT,
    font_body: HFONT,
    font_sub: HFONT,
    font_btn: HFONT,
    brush_input: HBRUSH,
    brush_input_disabled: HBRUSH,
    icon_small: HICON,
    icon_big: HICON,
}

impl Resources {
    fn new(dpi: i32) -> Self {
        unsafe {
            Self {
                font_brand: ui::make_font(dpi, 15.0, 700, false),
                font_page_title: ui::make_font(dpi, 18.0, 700, false),
                font_card_title: ui::make_font(dpi, 14.0, 700, false),
                font_body: ui::make_font(dpi, 13.0, 400, false),
                font_sub: ui::make_font(dpi, 11.5, 400, false),
                font_btn: ui::make_font(dpi, 12.5, 600, false),
                brush_input: CreateSolidBrush(ui::colorref(ui::INPUT)),
                brush_input_disabled: CreateSolidBrush(ui::colorref(ui::INPUT_DISABLED)),
                icon_small: ui::create_brand_icon(GetSystemMetrics(SM_CXSMICON).max(16), ui::REC_BRAND),
                icon_big: ui::create_brand_icon(GetSystemMetrics(SM_CXICON).max(32), ui::REC_BRAND),
            }
        }
    }
}

impl Drop for Resources {
    fn drop(&mut self) {
        unsafe {
            for f in [
                self.font_brand,
                self.font_page_title,
                self.font_card_title,
                self.font_body,
                self.font_sub,
                self.font_btn,
            ] {
                if !f.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(f.0));
                }
            }
            for b in [self.brush_input, self.brush_input_disabled] {
                if !b.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(b.0));
                }
            }
            for i in [self.icon_small, self.icon_big] {
                if !i.0.is_null() {
                    let _ = DestroyIcon(i);
                }
            }
        }
    }
}

struct UiState {
    hwnd: HWND,
    current: Settings,
    draft: DraftState,
    mic_ids: Vec<String>,
    page: usize,
    scale: f32,
    res: Resources,
    page_controls: [Vec<i32>; 4],
    owner_draw_ids: Vec<i32>,
    hovered: Option<HWND>,
    focus_edit: Option<i32>,
}

unsafe impl Send for UiState {}

static UI: Mutex<Option<UiState>> = Mutex::new(None);

pub fn is_open() -> bool {
    UI.lock().ok().map(|guard| guard.is_some()).unwrap_or(false)
}

pub fn window() -> Option<HWND> {
    UI.lock().ok().and_then(|guard| guard.as_ref().map(|state| state.hwnd))
}

pub fn focus() {
    if let Ok(guard) = UI.lock() {
        if let Some(state) = guard.as_ref() {
            unsafe {
                let _ = ShowWindow(state.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(state.hwnd);
            }
        }
    }
}

pub fn open(owner: HWND, current: &Settings) {
    if is_open() {
        focus();
        return;
    }
    crate::diagnostics::note_event("settings-open", Some(&current.output_dir));
    unsafe {
        let module = match GetModuleHandleW(None) {
            Ok(module) => module,
            Err(_) => return,
        };
        let class = wide(SETTINGS_CLASS);
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(settings_proc),
            hInstance: HINSTANCE(module.0),
            hCursor: cursor,
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let title = wide("RecFrame 设置");
        let work = ui::monitor_work_rect_under_cursor();
        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            style,
            work.left + 60,
            work.top + 60,
            WIN_W,
            WIN_H,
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

        let dpi = ui::dpi_for_window(hwnd);
        let scale = dpi as f32 / 96.0;
        let s = |v: i32| -> i32 { (v as f32 * scale).round() as i32 };
        let client_w = s(WIN_W);
        let client_h = s(WIN_H);
        let mut frame = RECT { left: 0, top: 0, right: client_w, bottom: client_h };
        let _ = AdjustWindowRectExForDpi(&mut frame, style, false, WINDOW_EX_STYLE(0), dpi as u32);
        let win_w = frame.right - frame.left;
        let win_h = frame.bottom - frame.top;
        let x = work.left + ((work.right - work.left - win_w) / 2).max(0);
        let y = work.top + ((work.bottom - work.top - win_h) / 2).max(0);
        let _ = SetWindowPos(hwnd, None, x, y, win_w, win_h, SWP_NOZORDER);

        ui::apply_window_chrome(hwnd);
        let res = Resources::new(dpi);
        ui::set_window_icons(hwnd, res.icon_small, res.icon_big);

        let instance = Some(HINSTANCE(module.0));
        let owner_btn = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32);
        let combo_style = WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | WS_VSCROLL
            | WINDOW_STYLE(windows::Win32::UI::WindowsAndMessaging::CBS_DROPDOWNLIST as u32);
        let edit_style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32);

        let add = |class: &str, text: &str, st: WINDOW_STYLE, x: i32, y: i32, w: i32, h: i32, id: i32, font: HFONT| -> HWND {
            let class_w = wide(class);
            let text_w = wide(text);
            let control = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class_w.as_ptr()),
                PCWSTR(text_w.as_ptr()),
                st,
                s(x),
                s(y),
                s(w),
                s(h),
                Some(hwnd),
                Some(HMENU(id as usize as *mut c_void)),
                instance,
                None,
            )
            .unwrap_or_default();
            SendMessageW(control, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(0)));
            control
        };

        // 左侧导航
        for (idx, text) in ["常规", "快捷键与目标", "画面与声音", "边框与提示"].iter().enumerate() {
            add("BUTTON", text, owner_btn, 12, 72 + idx as i32 * 42, 152, 36, ID_NAV_GENERAL + idx as i32, res.font_btn);
        }

        // 页 0：常规
        add("EDIT", &current.output_dir.to_string_lossy(), edit_style, 224, 151, 364, 18, ID_DIR_EDIT, res.font_body);
        add("BUTTON", "浏览…", owner_btn, 604, 144, 76, 32, ID_BROWSE, res.font_btn);
        add("BUTTON", "", owner_btn, 634, 276, 46, 28, ID_AUTOSTART, res.font_btn);
        add("BUTTON", "", owner_btn, 634, 334, 46, 28, ID_TRIM, res.font_btn);
        add("BUTTON", "清理缓存", owner_btn, 546, 390, 76, 28, ID_CLEAN_CACHE_NOW, res.font_btn);
        add("BUTTON", "", owner_btn, 634, 390, 46, 28, ID_AUTO_CLEAN, res.font_btn);

        // 页 1：快捷键与目标
        let key_start = add("COMBOBOX", "", combo_style, 300, 120, 108, 220, ID_KEY_START, res.font_body);
        for (_, name) in KEY_CHOICES {
            add_combo_item(key_start, name);
        }
        for (i, (id, text)) in [(ID_START_CTRL, "Ctrl"), (ID_START_ALT, "Alt"), (ID_START_SHIFT, "Shift"), (ID_START_WIN, "Win")].iter().enumerate() {
            add("BUTTON", text, owner_btn, 416 + i as i32 * 66, 120, 60, 28, *id, res.font_btn);
        }
        let key_pause = add("COMBOBOX", "", combo_style, 300, 158, 108, 220, ID_KEY_PAUSE, res.font_body);
        for (_, name) in KEY_CHOICES {
            add_combo_item(key_pause, name);
        }
        for (i, (id, text)) in [(ID_PAUSE_CTRL, "Ctrl"), (ID_PAUSE_ALT, "Alt"), (ID_PAUSE_SHIFT, "Shift"), (ID_PAUSE_WIN, "Win")].iter().enumerate() {
            add("BUTTON", text, owner_btn, 416 + i as i32 * 66, 158, 60, 28, *id, res.font_btn);
        }
        add("BUTTON", "", owner_btn, 216, 288, 148, 84, ID_TARGET_MOUSE, res.font_btn);
        add("BUTTON", "", owner_btn, 374, 288, 148, 84, ID_TARGET_ASK, res.font_btn);
        add("BUTTON", "", owner_btn, 532, 288, 148, 84, ID_TARGET_LAST, res.font_btn);
        let countdown = add("COMBOBOX", "", combo_style, 576, 396, 104, 180, ID_COUNTDOWN, res.font_body);
        for name in ["关闭", "3 秒", "5 秒"] {
            add_combo_item(countdown, name);
        }

        // 页 2：画面与声音
        let fps = add("COMBOBOX", "", combo_style, 266, 118, 174, 220, ID_FPS, res.font_body);
        for v in FPS_CHOICES {
            add_combo_item(fps, &format!("{v} FPS"));
        }
        add_combo_item(fps, "跟随显示器刷新率");
        let res_combo = add("COMBOBOX", "", combo_style, 508, 118, 172, 220, ID_RESOLUTION, res.font_body);
        add_combo_item(res_combo, "原生分辨率");
        for h in RESOLUTION_CHOICES {
            add_combo_item(res_combo, &format!("{h}p"));
        }
        add_combo_item(res_combo, "自定义（上限）");
        add("EDIT", "", edit_style, 312, 159, 60, 18, ID_CUSTOM_W, res.font_body);
        add("EDIT", "", edit_style, 408, 159, 60, 18, ID_CUSTOM_H, res.font_body);

        let bitrate = add("COMBOBOX", "", combo_style, 304, 192, 134, 220, ID_BITRATE, res.font_body);
        add_combo_item(bitrate, "自动");
        for mbps in BITRATE_CHOICES {
            add_combo_item(bitrate, &format!("{mbps} Mbps"));
        }
        add_combo_item(bitrate, "自定义");
        add("EDIT", "", edit_style, 456, 197, 54, 18, ID_CUSTOM_BITRATE, res.font_body);
        add("BUTTON", "", owner_btn, 634, 266, 46, 28, ID_RECORD_CURSOR, res.font_btn);

        add("BUTTON", "", owner_btn, 634, 356, 46, 28, ID_SOUND_SYSTEM, res.font_btn);
        add("BUTTON", "", owner_btn, 634, 402, 46, 28, ID_MIC, res.font_btn);
        let mics = audio::microphones();
        let mic_combo = add("COMBOBOX", "", combo_style, 304, 438, 376, 240, ID_MIC_DEVICE, res.font_body);
        add_combo_item(mic_combo, "系统默认麦克风");
        let mut mic_ids = vec![String::new()];
        for device in &mics {
            add_combo_item(mic_combo, &device.name);
            mic_ids.push(device.id.clone());
        }

        // 页 3：边框与提示
        add("BUTTON", "", owner_btn, 634, 276, 46, 28, ID_SHOW_BORDER, res.font_btn);
        add("BUTTON", "", owner_btn, 634, 328, 46, 28, ID_RECORD_BORDER, res.font_btn);
        add("BUTTON", "", owner_btn, 634, 380, 46, 28, ID_RECORD_BAR, res.font_btn);
        add("BUTTON", "试听", owner_btn, 562, 434, 60, 28, ID_TEST_SOUND, res.font_btn);
        add("BUTTON", "", owner_btn, 634, 434, 46, 28, ID_SOUND_EFFECTS, res.font_btn);

        // 底栏按钮
        add("BUTTON", "取消", owner_btn, 508, 500, 88, 34, 2, res.font_btn);
        add("BUTTON", "保存", owner_btn, 608, 500, 88, 34, 1, res.font_btn);
        let _ = SendMessageW(hwnd, DM_SETDEFID, Some(WPARAM(1)), Some(LPARAM(0)));

        let page_controls = [
            vec![ID_DIR_EDIT, ID_BROWSE, ID_AUTOSTART, ID_TRIM, ID_AUTO_CLEAN, ID_CLEAN_CACHE_NOW],
            vec![
                ID_KEY_START, ID_START_CTRL, ID_START_ALT, ID_START_SHIFT, ID_START_WIN,
                ID_KEY_PAUSE, ID_PAUSE_CTRL, ID_PAUSE_ALT, ID_PAUSE_SHIFT, ID_PAUSE_WIN,
                ID_TARGET_MOUSE, ID_TARGET_ASK, ID_TARGET_LAST, ID_COUNTDOWN,
            ],
            vec![
                ID_FPS, ID_RESOLUTION, ID_CUSTOM_W, ID_CUSTOM_H, ID_BITRATE, ID_CUSTOM_BITRATE,
                ID_RECORD_CURSOR, ID_SOUND_SYSTEM, ID_MIC, ID_MIC_DEVICE,
            ],
            vec![ID_SHOW_BORDER, ID_RECORD_BORDER, ID_RECORD_BAR, ID_SOUND_EFFECTS, ID_TEST_SOUND],
        ];
        let owner_draw_ids = vec![
            ID_NAV_GENERAL, ID_NAV_HOTKEY, ID_NAV_MEDIA, ID_NAV_OVERLAY,
            ID_BROWSE, ID_AUTOSTART, ID_TRIM, ID_AUTO_CLEAN, ID_CLEAN_CACHE_NOW,
            ID_START_CTRL, ID_START_ALT, ID_START_SHIFT, ID_START_WIN,
            ID_PAUSE_CTRL, ID_PAUSE_ALT, ID_PAUSE_SHIFT, ID_PAUSE_WIN,
            ID_TARGET_MOUSE, ID_TARGET_ASK, ID_TARGET_LAST,
            ID_RECORD_CURSOR, ID_SOUND_SYSTEM, ID_MIC,
            ID_SHOW_BORDER, ID_RECORD_BORDER, ID_RECORD_BAR, ID_SOUND_EFFECTS, ID_TEST_SOUND,
            1, 2,
        ];

        let draft = DraftState::from_settings(current);
        if let Ok(mut guard) = UI.lock() {
            *guard = Some(UiState {
                hwnd,
                current: current.clone(),
                draft,
                mic_ids,
                page: 0,
                scale,
                res,
                page_controls,
                owner_draw_ids,
                hovered: None,
                focus_edit: None,
            });
        }

        populate(hwnd, current);
        apply_page_visibility(hwnd, 0);
        sync_enabled(hwnd);

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe fn add_combo_item(combo: HWND, text: &str) {
    let wide = wide(text);
    SendMessageW(combo, CB_ADDSTRING, Some(WPARAM(0)), Some(LPARAM(wide.as_ptr() as isize)));
}

unsafe fn populate(hwnd: HWND, settings: &Settings) {
    set_combo(hwnd, ID_KEY_START, key_index(settings.start_stop.key) as i32);
    set_combo(hwnd, ID_KEY_PAUSE, key_index(settings.pause_resume.key) as i32);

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

    let (br_index, custom_mbps) = match settings.bitrate {
        BitrateMode::Auto => (0, 20),
        BitrateMode::FixedMbps(m) => match BITRATE_CHOICES.iter().position(|c| *c == m) {
            Some(pos) => ((pos + 1) as i32, m),
            None => ((BITRATE_CHOICES.len() + 1) as i32, m),
        },
    };
    set_combo(hwnd, ID_BITRATE, br_index);
    set_edit(hwnd, ID_CUSTOM_BITRATE, &custom_mbps.to_string());

    let mic_index = UI
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().and_then(|state| state.mic_ids.iter().position(|id| *id == settings.mic_device)))
        .unwrap_or(0);
    set_combo(hwnd, ID_MIC_DEVICE, mic_index as i32);
}

unsafe fn apply_page_visibility(hwnd: HWND, active_page: usize) {
    let groups = UI.lock().ok().and_then(|g| g.as_ref().map(|s| s.page_controls.clone()));
    let Some(groups) = groups else { return };
    for (p, ids) in groups.iter().enumerate() {
        let cmd = if p == active_page { SW_SHOW } else { SW_HIDE };
        for &id in ids {
            if let Ok(ctrl) = GetDlgItem(Some(hwnd), id) {
                let _ = ShowWindow(ctrl, cmd);
            }
        }
    }
}

unsafe fn sync_enabled(hwnd: HWND) {
    let custom_res = get_combo(hwnd, ID_RESOLUTION) == 5;
    let custom_br = get_combo(hwnd, ID_BITRATE) == (BITRATE_CHOICES.len() as i32 + 1);
    let (mic_on, border_on) = UI
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| (s.draft.record_microphone, s.draft.show_border)))
        .unwrap_or((false, true));

    for id in [ID_CUSTOM_W, ID_CUSTOM_H] {
        if let Ok(ctrl) = GetDlgItem(Some(hwnd), id) {
            let _ = EnableWindow(ctrl, custom_res);
            let _ = InvalidateRect(Some(ctrl), None, false);
        }
    }
    if let Ok(ctrl) = GetDlgItem(Some(hwnd), ID_CUSTOM_BITRATE) {
        let _ = EnableWindow(ctrl, custom_br);
        let _ = InvalidateRect(Some(ctrl), None, false);
    }
    if let Ok(ctrl) = GetDlgItem(Some(hwnd), ID_MIC_DEVICE) {
        let _ = EnableWindow(ctrl, mic_on);
    }
    for id in [ID_RECORD_BORDER, ID_RECORD_BAR] {
        if let Ok(ctrl) = GetDlgItem(Some(hwnd), id) {
            let _ = EnableWindow(ctrl, border_on);
            let _ = InvalidateRect(Some(ctrl), None, false);
        }
    }
}

fn switch_page(hwnd: HWND, new_page: usize) {
    if new_page > 3 {
        return;
    }
    let changed = if let Ok(mut guard) = UI.lock() {
        if let Some(st) = guard.as_mut() {
            if st.page == new_page {
                false
            } else {
                st.page = new_page;
                true
            }
        } else {
            false
        }
    } else {
        false
    };
    if !changed {
        return;
    }
    unsafe {
        apply_page_visibility(hwnd, new_page);
        sync_enabled(hwnd);
        let _ = InvalidateRect(Some(hwnd), None, false);
        for id in [ID_NAV_GENERAL, ID_NAV_HOTKEY, ID_NAV_MEDIA, ID_NAV_OVERLAY] {
            if let Ok(ctrl) = GetDlgItem(Some(hwnd), id) {
                let _ = InvalidateRect(Some(ctrl), None, false);
            }
        }
    }
}

fn key_index(key: u32) -> usize {
    KEY_CHOICES.iter().position(|(code, _)| *code == key).unwrap_or(0)
}

unsafe fn set_combo(hwnd: HWND, id: i32, index: i32) {
    if let Ok(control) = GetDlgItem(Some(hwnd), id) {
        SendMessageW(control, CB_SETCURSEL, Some(WPARAM(index.max(0) as usize)), Some(LPARAM(0)));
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

unsafe fn get_combo(hwnd: HWND, id: i32) -> i32 {
    GetDlgItem(Some(hwnd), id)
        .ok()
        .map(|control| SendMessageW(control, CB_GETCURSEL, Some(WPARAM(0)), Some(LPARAM(0))).0 as i32)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// 窗口与卡片绘制（全双缓冲，严格 8px 栅格）
// ---------------------------------------------------------------------------

fn draw_card(canvas: &mut DibCanvas, x: f32, y: f32, w: f32, h: f32, scale: f32) {
    let r = 12.0 * scale;
    canvas.surface.fill_round_rect(x, y, w, h, r, ui::CARD, 1.0);
    canvas.surface.stroke_round_rect(x, y, w, h, r, 1.0 * scale, ui::BORDER, 1.0);
}

fn draw_edit_frame(canvas: &mut DibCanvas, x: f32, y: f32, w: f32, h: f32, focused: bool, enabled: bool, scale: f32) {
    let bg = if enabled { ui::INPUT } else { ui::INPUT_DISABLED };
    let border = if focused && enabled { ui::ACCENT } else { ui::BORDER_STRONG };
    let bw = if focused && enabled { 1.5 * scale } else { 1.0 * scale };
    canvas.surface.fill_round_rect(x, y, w, h, 7.0 * scale, bg, 1.0);
    canvas.surface.stroke_round_rect(x, y, w, h, 7.0 * scale, bw, border, 1.0);
}

fn draw_overlay_preview_scene(
    canvas: &mut DibCanvas,
    draft: &DraftState,
    res: &Resources,
    scale: f32,
) {
    let s = scale.max(1.0);
    let si = |v: i32| -> i32 { (v as f32 * s).round() as i32 };

    let sx = 216.0 * s;
    let sy = 90.0 * s;
    let sw = 224.0 * s;
    let sh = 112.0 * s;
    canvas.surface.fill_round_rect(sx, sy, sw, sh, 8.0 * s, (230, 225, 214), 1.0);
    canvas.surface.stroke_round_rect(sx, sy, sw, sh, 8.0 * s, 1.0 * s, ui::BORDER_STRONG, 1.0);

    canvas.surface.fill_round_rect(sx + 20.0 * s, sy + 20.0 * s, 128.0 * s, 70.0 * s, 6.0 * s, ui::CARD, 1.0);
    canvas.surface.stroke_round_rect(sx + 20.0 * s, sy + 20.0 * s, 128.0 * s, 70.0 * s, 6.0 * s, 1.0 * s, ui::BORDER, 1.0);
    canvas.surface.fill_round_rect(sx + 30.0 * s, sy + 30.0 * s, 54.0 * s, 6.0 * s, 3.0 * s, ui::BORDER_STRONG, 1.0);
    canvas.surface.fill_round_rect(sx + 30.0 * s, sy + 42.0 * s, 96.0 * s, 5.0 * s, 2.5 * s, ui::DIVIDER, 1.0);
    canvas.surface.fill_round_rect(sx + 30.0 * s, sy + 52.0 * s, 76.0 * s, 5.0 * s, 2.5 * s, ui::DIVIDER, 1.0);

    let sony_red = (232, 54, 62);
    if draft.show_border {
        let bx = sx + 5.0 * s;
        let by = sy + 5.0 * s;
        let bw = sw - 10.0 * s;
        let bh = sh - 10.0 * s;
        canvas.surface.stroke_round_rect(bx, by, bw, bh, 6.0 * s, 1.4 * s, sony_red, 0.56);
        let arm = 12.0 * s;
        let t = 2.4 * s;
        let off = 2.0 * s;
        canvas.surface.fill_rect(bx + off, by, arm - off, t, sony_red, 0.98);
        canvas.surface.fill_rect(bx, by + off, t, arm - off, sony_red, 0.98);
        canvas.surface.fill_rect(bx + bw - arm, by, arm - off, t, sony_red, 0.98);
        canvas.surface.fill_rect(bx + bw - t, by + off, t, arm - off, sony_red, 0.98);
        canvas.surface.fill_rect(bx + off, by + bh - t, arm - off, t, sony_red, 0.98);
        canvas.surface.fill_rect(bx, by + bh - arm, t, arm - off, sony_red, 0.98);
        canvas.surface.fill_rect(bx + bw - arm, by + bh - t, arm - off, t, sony_red, 0.98);
        canvas.surface.fill_rect(bx + bw - t, by + bh - arm, t, arm - off, sony_red, 0.98);

        let pill_w = 88.0 * s;
        let pill_h = 18.0 * s;
        let px = sx + (sw - pill_w) * 0.5;
        let py = sy + 10.0 * s;
        canvas.surface.fill_round_rect(px, py, pill_w, pill_h, pill_h * 0.5, (24, 26, 30), 0.92);
        canvas.surface.fill_circle(px + 9.0 * s, py + pill_h * 0.5, 2.8 * s, sony_red, 1.0);
        canvas.surface.fill_round_rect(px + 16.0 * s, py + 7.0 * s, 22.0 * s, 4.0 * s, 2.0 * s, ui::CARD, 0.9);
        canvas.surface.fill_round_rect(px + 44.0 * s, py + 7.0 * s, 32.0 * s, 4.0 * s, 2.0 * s, ui::INK_DISABLED, 0.7);
    }

    let border_dot = if !draft.show_border {
        ui::INK_DISABLED
    } else if draft.record_border {
        sony_red
    } else {
        ui::ACCENT
    };
    let bar_dot = if !draft.show_border {
        ui::INK_DISABLED
    } else if draft.record_control_bar {
        sony_red
    } else {
        ui::ACCENT
    };
    let sound_dot = if draft.sound_effects { ui::ACCENT } else { ui::INK_DISABLED };
    canvas.surface.fill_circle(462.0 * s, 128.0 * s, 4.0 * s, border_dot, 1.0);
    canvas.surface.fill_circle(462.0 * s, 152.0 * s, 4.0 * s, bar_dot, 1.0);
    canvas.surface.fill_circle(462.0 * s, 176.0 * s, 4.0 * s, sound_dot, 1.0);

    canvas.flush_pixels();

    let border_desc = if !draft.show_border {
        "取景边框：已关闭"
    } else if draft.record_border {
        "取景边框：写入成片"
    } else {
        "取景边框：仅屏幕可见"
    };
    let bar_desc = if !draft.show_border {
        "控制条：已关闭"
    } else if draft.record_control_bar {
        "控制条：写入成片"
    } else {
        "控制条：仅屏幕可见"
    };
    let sound_desc = if draft.sound_effects {
        "提示音效：开启（不进成片）"
    } else {
        "提示音效：已关闭"
    };

    canvas.draw_text(
        res.font_card_title,
        "当前生效方式",
        RECT { left: si(456), top: si(90), right: si(680), bottom: si(112) },
        ui::INK,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    canvas.draw_text(
        res.font_body,
        border_desc,
        RECT { left: si(472), top: si(117), right: si(684), bottom: si(139) },
        ui::INK_MUTED,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    canvas.draw_text(
        res.font_body,
        bar_desc,
        RECT { left: si(472), top: si(141), right: si(684), bottom: si(163) },
        ui::INK_MUTED,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    canvas.draw_text(
        res.font_body,
        sound_desc,
        RECT { left: si(472), top: si(165), right: si(684), bottom: si(187) },
        ui::INK_MUTED,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    canvas.draw_text(
        res.font_sub,
        "纯键盘极简控制 · PrtSc 一键录/停",
        RECT { left: si(456), top: si(190), right: si(684), bottom: si(208) },
        ui::INK_SUB,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
}

fn paint_settings_surface(
    canvas: &mut DibCanvas,
    page: usize,
    draft: &DraftState,
    res: &Resources,
    scale: f32,
    focus_edit: Option<i32>,
    custom_res_enabled: bool,
    custom_br_enabled: bool,
) {
    let w = canvas.surface.width;
    let h = canvas.surface.height;
    let s = scale.max(1.0);
    let si = |v: i32| -> i32 { (v as f32 * s).round() as i32 };

    canvas.surface.fill(ui::CANVAS);
    canvas.surface.fill_rect(0.0, 0.0, SIDEBAR_W as f32 * s, h as f32, ui::SIDEBAR, 1.0);
    canvas.surface.fill_rect(SIDEBAR_W as f32 * s, 0.0, 1.0, h as f32, ui::DIVIDER, 1.0);
    canvas.surface.fill_rect(SIDEBAR_W as f32 * s + 1.0, (h - si(62)) as f32, (w - si(SIDEBAR_W)) as f32, 1.0, ui::DIVIDER, 1.0);

    let icon_sz = si(26).max(18);
    let icon_surf = ui::render_brand_pixels(icon_sz, ui::REC_BRAND);
    let ix0 = si(16);
    let iy0 = si(18);
    for py in 0..icon_sz {
        for px in 0..icon_sz {
            let p = icon_surf.pixels[(py * icon_sz + px) as usize];
            let a = ((p >> 24) & 0xFF) as f32 / 255.0;
            if a > 0.002 {
                let c = (((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8);
                canvas.surface.blend_opaque(ix0 + px, iy0 + py, c, a);
            }
        }
    }

    match page {
        0 => {
            draw_card(canvas, 200.0 * s, 76.0 * s, 496.0 * s, 134.0 * s, s);
            draw_edit_frame(canvas, 216.0 * s, 144.0 * s, 380.0 * s, 32.0 * s, focus_edit == Some(ID_DIR_EDIT), true, s);
            draw_card(canvas, 200.0 * s, 224.0 * s, 496.0 * s, 214.0 * s, s);
            canvas.surface.fill_rect(216.0 * s, 320.0 * s, 464.0 * s, 1.0, ui::DIVIDER, 1.0);
            canvas.surface.fill_rect(216.0 * s, 376.0 * s, 464.0 * s, 1.0, ui::DIVIDER, 1.0);
        }
        1 => {
            draw_card(canvas, 200.0 * s, 76.0 * s, 496.0 * s, 156.0 * s, s);
            draw_card(canvas, 200.0 * s, 246.0 * s, 496.0 * s, 198.0 * s, s);
            canvas.surface.fill_rect(216.0 * s, 384.0 * s, 464.0 * s, 1.0, ui::DIVIDER, 1.0);
        }
        2 => {
            draw_card(canvas, 200.0 * s, 76.0 * s, 496.0 * s, 230.0 * s, s);
            draw_edit_frame(canvas, 304.0 * s, 154.0 * s, 76.0 * s, 28.0 * s, focus_edit == Some(ID_CUSTOM_W), custom_res_enabled, s);
            draw_edit_frame(canvas, 400.0 * s, 154.0 * s, 76.0 * s, 28.0 * s, focus_edit == Some(ID_CUSTOM_H), custom_res_enabled, s);
            draw_edit_frame(canvas, 448.0 * s, 192.0 * s, 70.0 * s, 28.0 * s, focus_edit == Some(ID_CUSTOM_BITRATE), custom_br_enabled, s);
            canvas.surface.fill_rect(216.0 * s, 250.0 * s, 464.0 * s, 1.0, ui::DIVIDER, 1.0);

            draw_card(canvas, 200.0 * s, 318.0 * s, 496.0 * s, 160.0 * s, s);
            canvas.surface.fill_rect(216.0 * s, 392.0 * s, 464.0 * s, 1.0, ui::DIVIDER, 1.0);
        }
        _ => {
            draw_card(canvas, 200.0 * s, 76.0 * s, 496.0 * s, 140.0 * s, s);
            draw_card(canvas, 200.0 * s, 228.0 * s, 496.0 * s, 250.0 * s, s);
            canvas.surface.fill_rect(216.0 * s, 316.0 * s, 464.0 * s, 1.0, ui::DIVIDER, 1.0);
            canvas.surface.fill_rect(216.0 * s, 368.0 * s, 464.0 * s, 1.0, ui::DIVIDER, 1.0);
            canvas.surface.fill_rect(216.0 * s, 420.0 * s, 464.0 * s, 1.0, ui::DIVIDER, 1.0);
            draw_overlay_preview_scene(canvas, draft, res, s);
        }
    }

    if page != 3 {
        canvas.flush_pixels();
    }

    canvas.draw_text(
        res.font_brand,
        "RecFrame",
        RECT { left: si(50), top: si(15), right: si(166), bottom: si(35) },
        ui::INK,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    canvas.draw_text(
        res.font_sub,
        "v0.2.0",
        RECT { left: si(50), top: si(34), right: si(166), bottom: si(50) },
        ui::INK_SUB,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    canvas.draw_text(
        res.font_sub,
        "GPL-3.0 · 本地录制",
        RECT { left: si(16), top: si(506), right: si(164), bottom: si(528) },
        ui::INK_SUB,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    canvas.draw_text(
        res.font_sub,
        "设置保存后立即生效",
        RECT { left: si(200), top: si(506), right: si(496), bottom: si(528) },
        ui::INK_SUB,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    let (title, subtitle) = match page {
        0 => ("常规", "录像保存目录、自动优化内存与临时缓存清理"),
        1 => ("快捷键与目标", "全局热键组合、默认录制目标与开始前倒计时"),
        2 => ("画面与声音", "帧率、分辨率、视频码率、鼠标光标与音频混音"),
        _ => ("边框与提示", "电影机取景边框、浮动控制条与防串音微音效"),
    };
    canvas.draw_text(
        res.font_page_title,
        title,
        RECT { left: si(200), top: si(18), right: si(696), bottom: si(44) },
        ui::INK,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    canvas.draw_text(
        res.font_sub,
        subtitle,
        RECT { left: si(200), top: si(46), right: si(696), bottom: si(66) },
        ui::INK_SUB,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    match page {
        0 => {
            canvas.draw_text(
                res.font_card_title,
                "保存位置",
                RECT { left: si(216), top: si(88), right: si(680), bottom: si(112) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "成片自动保存到所选文件夹，临时标记放在其下的 Cache 目录。",
                RECT { left: si(216), top: si(114), right: si(680), bottom: si(134) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "默认路径为 C:\\Recording；若目录不可写将自动回退到应用数据目录。",
                RECT { left: si(216), top: si(184), right: si(680), bottom: si(202) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );

            canvas.draw_text(
                res.font_card_title,
                "自动运行与资源优化",
                RECT { left: si(216), top: si(236), right: si(680), bottom: si(260) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "登录 Windows 后自动启动",
                RECT { left: si(216), top: si(268), right: si(620), bottom: si(290) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "开机后只待在托盘监听快捷键，不会自动开始录制",
                RECT { left: si(216), top: si(290), right: si(620), bottom: si(310) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "录制后自动优化闲置内存",
                RECT { left: si(216), top: si(326), right: si(620), bottom: si(348) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "默认开启；仅在录制收尾后整理 RecFrame 自身工作集",
                RECT { left: si(216), top: si(348), right: si(620), bottom: si(368) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "录制后自动清理临时缓存",
                RECT { left: si(216), top: si(382), right: si(538), bottom: si(404) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "默认开启；只清理 Cache 临时文件，绝不删录像",
                RECT { left: si(216), top: si(404), right: si(538), bottom: si(424) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }
        1 => {
            canvas.draw_text(
                res.font_card_title,
                "全局快捷键",
                RECT { left: si(216), top: si(88), right: si(680), bottom: si(112) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "开始 / 结束",
                RECT { left: si(216), top: si(122), right: si(296), bottom: si(146) },
                ui::INK_MUTED,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "暂停 / 继续",
                RECT { left: si(216), top: si(160), right: si(296), bottom: si(184) },
                ui::INK_MUTED,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "两组热键不能相同；若被系统或其他程序占用，保存时会立刻提示更换。",
                RECT { left: si(216), top: si(200), right: si(680), bottom: si(220) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );

            canvas.draw_text(
                res.font_card_title,
                "录制目标与倒计时",
                RECT { left: si(216), top: si(258), right: si(680), bottom: si(282) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                &draft.last_target_text,
                RECT { left: si(216), top: si(398), right: si(476), bottom: si(422) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
            canvas.draw_text(
                res.font_body,
                "开始前倒计时",
                RECT { left: si(484), top: si(398), right: si(572), bottom: si(422) },
                ui::INK_MUTED,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }
        2 => {
            canvas.draw_text(
                res.font_card_title,
                "画面参数",
                RECT { left: si(216), top: si(86), right: si(680), bottom: si(110) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "帧率",
                RECT { left: si(216), top: si(120), right: si(264), bottom: si(144) },
                ui::INK_MUTED,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "分辨率",
                RECT { left: si(454), top: si(120), right: si(504), bottom: si(144) },
                ui::INK_MUTED,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "自定义上限",
                RECT { left: si(216), top: si(156), right: si(300), bottom: si(180) },
                if custom_res_enabled { ui::INK_MUTED } else { ui::INK_DISABLED },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "×",
                RECT { left: si(384), top: si(156), right: si(398), bottom: si(180) },
                if custom_res_enabled { ui::INK_MUTED } else { ui::INK_DISABLED },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "只缩小不放大，宽高自动取偶数",
                RECT { left: si(490), top: si(156), right: si(680), bottom: si(180) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "视频码率",
                RECT { left: si(216), top: si(194), right: si(300), bottom: si(218) },
                ui::INK_MUTED,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "Mbps",
                RECT { left: si(524), top: si(194), right: si(564), bottom: si(218) },
                if custom_br_enabled { ui::INK_MUTED } else { ui::INK_DISABLED },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "范围 1–200",
                RECT { left: si(566), top: si(194), right: si(684), bottom: si(218) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "默认采用 GPU 硬件 NV12 直出编码；帧率为目标上限，实际表现以设备为准。",
                RECT { left: si(216), top: si(226), right: si(684), bottom: si(244) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "录制鼠标光标",
                RECT { left: si(216), top: si(258), right: si(620), bottom: si(280) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "开启时将鼠标指针录进视频，关闭则录纯画面",
                RECT { left: si(216), top: si(280), right: si(620), bottom: si(298) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );

            canvas.draw_text(
                res.font_card_title,
                "声音采集",
                RECT { left: si(216), top: si(328), right: si(680), bottom: si(350) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "录制系统声音",
                RECT { left: si(216), top: si(352), right: si(620), bottom: si(372) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "默认开启，收录桌面播放的所有声音",
                RECT { left: si(216), top: si(372), right: si(620), bottom: si(390) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "录制麦克风",
                RECT { left: si(216), top: si(396), right: si(620), bottom: si(416) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "开启后与系统声音混合为一条 AAC 音轨",
                RECT { left: si(216), top: si(416), right: si(620), bottom: si(434) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "麦克风设备",
                RECT { left: si(216), top: si(440), right: si(300), bottom: si(464) },
                if draft.record_microphone { ui::INK_MUTED } else { ui::INK_DISABLED },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }
        _ => {
            canvas.draw_text(
                res.font_card_title,
                "监看边框与提示音",
                RECT { left: si(216), top: si(240), right: si(680), bottom: si(264) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "显示录制边框与控制条",
                RECT { left: si(216), top: si(268), right: si(620), bottom: si(290) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "录制和倒计时期间在屏幕显示取景角标与计时胶囊（点击穿透）",
                RECT { left: si(216), top: si(290), right: si(620), bottom: si(310) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            let sub_color = if draft.show_border { ui::INK } else { ui::INK_DISABLED };
            let sub_hint = if draft.show_border { ui::INK_SUB } else { ui::INK_DISABLED };
            canvas.draw_text(
                res.font_body,
                "把边框录入视频",
                RECT { left: si(216), top: si(320), right: si(620), bottom: si(342) },
                sub_color,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "默认不录入；若系统无法排除将自动隐藏",
                RECT { left: si(216), top: si(342), right: si(620), bottom: si(362) },
                sub_hint,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "把控制条录入视频",
                RECT { left: si(216), top: si(372), right: si(620), bottom: si(394) },
                sub_color,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "默认不录入；可与边框分开控制是否进入成片",
                RECT { left: si(216), top: si(394), right: si(620), bottom: si(414) },
                sub_hint,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "录制提示音效",
                RECT { left: si(216), top: si(426), right: si(552), bottom: si(448) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "开始、暂停与结束时的轻柔提示音，不串进成片",
                RECT { left: si(216), top: si(448), right: si(552), bottom: si(468) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }
    }
}

fn draw_owner_control(dis: &DRAWITEMSTRUCT, st: &UiState) {
    let id = dis.CtlID as i32;
    let hovered = st.hovered == Some(dis.hwndItem);
    let pressed = (dis.itemState.0 & ODS_SELECTED.0) != 0;
    let disabled = (dis.itemState.0 & ODS_DISABLED.0) != 0;
    let focused = (dis.itemState.0 & ODS_FOCUS.0) != 0;

    match id {
        ID_NAV_GENERAL | ID_NAV_HOTKEY | ID_NAV_MEDIA | ID_NAV_OVERLAY => {
            let idx = (id - ID_NAV_GENERAL) as usize;
            let (text, glyph) = match idx {
                0 => ("常规", GlyphKind::General),
                1 => ("快捷键与目标", GlyphKind::Hotkey),
                2 => ("画面与声音", GlyphKind::Media),
                _ => ("边框与提示", GlyphKind::Frame),
            };
            ui::draw_button(
                dis.hDC,
                dis.rcItem,
                text,
                st.res.font_btn,
                ButtonStyle::NavItem { active: st.page == idx, glyph },
                hovered,
                pressed,
                disabled,
                focused,
                ui::SIDEBAR,
                st.scale,
            );
        }
        1 => ui::draw_button(
            dis.hDC,
            dis.rcItem,
            "保存",
            st.res.font_btn,
            ButtonStyle::Primary,
            hovered,
            pressed,
            disabled,
            focused,
            ui::CANVAS,
            st.scale,
        ),
        2 => ui::draw_button(
            dis.hDC,
            dis.rcItem,
            "取消",
            st.res.font_btn,
            ButtonStyle::Secondary,
            hovered,
            pressed,
            disabled,
            focused,
            ui::CANVAS,
            st.scale,
        ),
        ID_BROWSE | ID_CLEAN_CACHE_NOW | ID_TEST_SOUND => {
            let text = match id {
                ID_BROWSE => "浏览…",
                ID_CLEAN_CACHE_NOW => "清理缓存",
                _ => "试听",
            };
            ui::draw_button(
                dis.hDC,
                dis.rcItem,
                text,
                st.res.font_btn,
                ButtonStyle::Secondary,
                hovered,
                pressed,
                disabled,
                focused,
                ui::CARD,
                st.scale,
            );
        }
        ID_START_CTRL | ID_START_ALT | ID_START_SHIFT | ID_START_WIN => {
            let (label, bit) = match id {
                ID_START_CTRL => ("Ctrl", MOD_CONTROL),
                ID_START_ALT => ("Alt", MOD_ALT),
                ID_START_SHIFT => ("Shift", MOD_SHIFT),
                _ => ("Win", MOD_WIN),
            };
            ui::draw_button(
                dis.hDC,
                dis.rcItem,
                label,
                st.res.font_btn,
                ButtonStyle::PillToggle { active: st.draft.start_mods & bit != 0 },
                hovered,
                pressed,
                disabled,
                focused,
                ui::CARD,
                st.scale,
            );
        }
        ID_PAUSE_CTRL | ID_PAUSE_ALT | ID_PAUSE_SHIFT | ID_PAUSE_WIN => {
            let (label, bit) = match id {
                ID_PAUSE_CTRL => ("Ctrl", MOD_CONTROL),
                ID_PAUSE_ALT => ("Alt", MOD_ALT),
                ID_PAUSE_SHIFT => ("Shift", MOD_SHIFT),
                _ => ("Win", MOD_WIN),
            };
            ui::draw_button(
                dis.hDC,
                dis.rcItem,
                label,
                st.res.font_btn,
                ButtonStyle::PillToggle { active: st.draft.pause_mods & bit != 0 },
                hovered,
                pressed,
                disabled,
                focused,
                ui::CARD,
                st.scale,
            );
        }
        ID_TARGET_MOUSE | ID_TARGET_ASK | ID_TARGET_LAST => {
            let (mode, glyph, title, sub) = match id {
                ID_TARGET_MOUSE => (TargetMode::Mouse, GlyphKind::Monitor, "鼠标所在显示器", "自动录光标所在屏幕"),
                ID_TARGET_ASK => (TargetMode::Ask, GlyphKind::TargetAsk, "每次询问", "选显示器、窗口或框选"),
                _ => (TargetMode::Last, GlyphKind::TargetLast, "沿用上次目标", "复用上次显示器或区域"),
            };
            ui::draw_target_card(
                dis.hDC,
                dis.rcItem,
                glyph,
                title,
                sub,
                st.res.font_btn,
                st.res.font_sub,
                st.draft.target == mode,
                hovered,
                pressed,
                focused,
                ui::CARD,
                st.scale,
            );
        }
        ID_AUTOSTART
        | ID_TRIM
        | ID_AUTO_CLEAN
        | ID_RECORD_CURSOR
        | ID_SOUND_SYSTEM
        | ID_MIC
        | ID_SHOW_BORDER
        | ID_RECORD_BORDER
        | ID_RECORD_BAR
        | ID_SOUND_EFFECTS => {
            let checked = match id {
                ID_AUTOSTART => st.draft.autostart,
                ID_TRIM => st.draft.trim_memory,
                ID_AUTO_CLEAN => st.draft.auto_clean_cache,
                ID_RECORD_CURSOR => st.draft.record_cursor,
                ID_SOUND_SYSTEM => st.draft.record_system_audio,
                ID_MIC => st.draft.record_microphone,
                ID_SHOW_BORDER => st.draft.show_border,
                ID_RECORD_BORDER => st.draft.record_border,
                ID_RECORD_BAR => st.draft.record_control_bar,
                _ => st.draft.sound_effects,
            };
            ui::draw_toggle(dis.hDC, dis.rcItem, checked, hovered, disabled, focused, ui::CARD, st.scale);
        }
        _ => {}
    }
}

unsafe fn toggle_draft_control(hwnd: HWND, id: i32) {
    let page = {
        let Ok(mut guard) = UI.lock() else { return };
        let Some(st) = guard.as_mut() else { return };
        match id {
            ID_AUTOSTART => st.draft.autostart = !st.draft.autostart,
            ID_TRIM => st.draft.trim_memory = !st.draft.trim_memory,
            ID_AUTO_CLEAN => st.draft.auto_clean_cache = !st.draft.auto_clean_cache,
            ID_RECORD_CURSOR => st.draft.record_cursor = !st.draft.record_cursor,
            ID_SOUND_SYSTEM => st.draft.record_system_audio = !st.draft.record_system_audio,
            ID_MIC => st.draft.record_microphone = !st.draft.record_microphone,
            ID_SHOW_BORDER => st.draft.show_border = !st.draft.show_border,
            ID_RECORD_BORDER => {
                if !st.draft.show_border {
                    return;
                }
                st.draft.record_border = !st.draft.record_border;
            }
            ID_RECORD_BAR => {
                if !st.draft.show_border {
                    return;
                }
                st.draft.record_control_bar = !st.draft.record_control_bar;
            }
            ID_SOUND_EFFECTS => st.draft.sound_effects = !st.draft.sound_effects,
            _ => return,
        }
        st.page
    };
    if let Ok(ctrl) = GetDlgItem(Some(hwnd), id) {
        let _ = InvalidateRect(Some(ctrl), None, false);
    }
    sync_enabled(hwnd);
    if page == 2 || page == 3 {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

unsafe fn clean_cache_now(hwnd: HWND) {
    let dir_text = get_text(hwnd, ID_DIR_EDIT);
    let base = if dir_text.is_empty() {
        Settings::default().output_dir
    } else {
        std::path::PathBuf::from(dir_text)
    };
    let cache_dir = base.join("Cache");
    match recorder::clean_cache_dir(&cache_dir) {
        Ok(removed) => {
            let msg = if removed == 0 {
                "Cache 目录里没有需要清理的临时文件。".to_string()
            } else {
                format!("已清理 {removed} 个临时缓存文件。")
            };
            show_info(hwnd, "清理完成", &msg);
        }
        Err(err) => show_error(hwnd, "清理缓存失败", &err.to_string()),
    }
}

unsafe fn collect(hwnd: HWND, current: &Settings) -> Result<Settings, String> {
    let output_dir = get_text(hwnd, ID_DIR_EDIT);
    if output_dir.is_empty() {
        return Err("保存目录不能为空。".to_string());
    }
    let output_dir = std::path::PathBuf::from(output_dir);
    if let Err(err) = crate::recorder::probe_writable(&output_dir) {
        return Err(format!("保存目录不可写：{err}"));
    }

    let draft = UI
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.draft.clone()))
        .ok_or_else(|| "窗口状态不可用。".to_string())?;

    let start_key_index = get_combo(hwnd, ID_KEY_START).clamp(0, KEY_CHOICES.len() as i32 - 1) as usize;
    let pause_key_index = get_combo(hwnd, ID_KEY_PAUSE).clamp(0, KEY_CHOICES.len() as i32 - 1) as usize;
    let start_stop = KeyCombo::new(draft.start_mods, KEY_CHOICES[start_key_index].0);
    let pause_resume = KeyCombo::new(draft.pause_mods, KEY_CHOICES[pause_key_index].0);
    if start_stop == pause_resume {
        return Err(format!(
            "开始/结束和暂停/继续不能是同一个组合（{}）。",
            start_stop.describe()
        ));
    }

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
    let br_idx = get_combo(hwnd, ID_BITRATE);
    let bitrate = if br_idx <= 0 {
        BitrateMode::Auto
    } else if br_idx <= BITRATE_CHOICES.len() as i32 {
        BitrateMode::FixedMbps(BITRATE_CHOICES[(br_idx - 1) as usize])
    } else {
        let mbps = get_text(hwnd, ID_CUSTOM_BITRATE)
            .parse::<u32>()
            .map_err(|_| "自定义码率要填 1 到 200 之间的整数（Mbps）。".to_string())?;
        if !(1..=200).contains(&mbps) {
            return Err("自定义码率要在 1 到 200 Mbps 之间。".to_string());
        }
        BitrateMode::FixedMbps(mbps)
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
        bitrate,
        record_cursor: draft.record_cursor,
        record_system_audio: draft.record_system_audio,
        record_microphone: draft.record_microphone,
        mic_device,
        target: draft.target,
        last_target: current.last_target,
        countdown_seconds,
        start_stop,
        pause_resume,
        show_border: draft.show_border,
        record_border: draft.record_border,
        record_control_bar: draft.record_control_bar,
        sound_effects: draft.sound_effects,
        trim_memory: draft.trim_memory,
        auto_clean_cache: draft.auto_clean_cache,
        autostart: draft.autostart,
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

unsafe fn show_info(hwnd: HWND, title: &str, message: &str) {
    let text = wide(message);
    let caption = wide(title);
    let _ = MessageBoxW(Some(hwnd), PCWSTR(text.as_ptr()), PCWSTR(caption.as_ptr()), MB_OK | MB_ICONINFORMATION);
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
                CoTaskMemFree(Some(name.0 as *const c_void));
            }
        }
    }
}

unsafe fn close(hwnd: HWND) {
    let _ = DestroyWindow(hwnd);
}

unsafe extern "system" fn settings_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        DM_GETDEFID => return LRESULT(((DC_HASDEFID << 16) | 1) as isize),
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let custom_res = get_combo(hwnd, ID_RESOLUTION) == 5;
            let custom_br = get_combo(hwnd, ID_BITRATE) == (BITRATE_CHOICES.len() as i32 + 1);
            if let Ok(guard) = UI.lock() {
                if let Some(st) = guard.as_ref() {
                    if let Some(mut canvas) = DibCanvas::new(rc.right - rc.left, rc.bottom - rc.top) {
                        paint_settings_surface(
                            &mut canvas,
                            st.page,
                            &st.draft,
                            &st.res,
                            st.scale,
                            st.focus_edit,
                            custom_res,
                            custom_br,
                        );
                        canvas.blit_to(hdc, 0, 0);
                    }
                }
            }
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut c_void);
            SetBkColor(hdc, ui::colorref(ui::INPUT));
            SetTextColor(hdc, ui::colorref(ui::INK));
            if let Ok(guard) = UI.lock() {
                if let Some(st) = guard.as_ref() {
                    return LRESULT(st.res.brush_input.0 as isize);
                }
            }
        }
        WM_CTLCOLORSTATIC => {
            let hdc = HDC(wparam.0 as *mut c_void);
            let ctrl = HWND(lparam.0 as *mut c_void);
            let enabled = IsWindowEnabled(ctrl).as_bool();
            if enabled {
                SetBkColor(hdc, ui::colorref(ui::INPUT));
                SetTextColor(hdc, ui::colorref(ui::INK));
            } else {
                SetBkColor(hdc, ui::colorref(ui::INPUT_DISABLED));
                SetTextColor(hdc, ui::colorref(ui::INK_DISABLED));
            }
            if let Ok(guard) = UI.lock() {
                if let Some(st) = guard.as_ref() {
                    return LRESULT(if enabled { st.res.brush_input.0 } else { st.res.brush_input_disabled.0 } as isize);
                }
            }
        }
        WM_DRAWITEM => {
            let dis = &*(lparam.0 as *const DRAWITEMSTRUCT);
            if let Ok(guard) = UI.lock() {
                if let Some(st) = guard.as_ref() {
                    draw_owner_control(dis, st);
                    return LRESULT(1);
                }
            }
        }
        WM_SETCURSOR => {
            let target = HWND(wparam.0 as *mut c_void);
            let is_owner = UI
                .lock()
                .ok()
                .and_then(|g| {
                    g.as_ref().map(|st| {
                        st.owner_draw_ids
                            .iter()
                            .any(|&id| GetDlgItem(Some(hwnd), id).ok() == Some(target))
                    })
                })
                .unwrap_or(false);
            let new_hover = if is_owner && IsWindowEnabled(target).as_bool() {
                Some(target)
            } else {
                None
            };
            let prev = if let Ok(mut guard) = UI.lock() {
                guard.as_mut().and_then(|st| {
                    if st.hovered != new_hover {
                        let old = st.hovered;
                        st.hovered = new_hover;
                        Some(old)
                    } else {
                        None
                    }
                })
            } else {
                None
            };
            if let Some(old) = prev {
                if let Some(h) = old {
                    let _ = InvalidateRect(Some(h), None, false);
                }
                if let Some(h) = new_hover {
                    let _ = InvalidateRect(Some(h), None, false);
                }
            }
            if new_hover.is_some() {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
                if let Ok(hand) = LoadCursorW(None, IDC_HAND) {
                    SetCursor(Some(hand));
                    return LRESULT(1);
                }
            }
        }
        WM_MOUSELEAVE => {
            let old = UI.lock().ok().and_then(|mut g| g.as_mut().and_then(|st| st.hovered.take()));
            if let Some(h) = old {
                let _ = InvalidateRect(Some(h), None, false);
            }
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let lx = (lparam.0 & 0xFFFF) as i16 as i32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let hit = UI.lock().ok().and_then(|g| {
                g.as_ref().and_then(|st| {
                    let s = st.scale;
                    let x_in = lx >= (216.0 * s) as i32 && lx <= (680.0 * s) as i32;
                    if !x_in {
                        return None;
                    }
                    let y = (ly as f32 / s).round() as i32;
                    match st.page {
                        0 if (266..=316).contains(&y) => Some(ID_AUTOSTART),
                        0 if (324..=372).contains(&y) => Some(ID_TRIM),
                        0 if (380..=428).contains(&y) && lx <= (538.0 * s) as i32 => Some(ID_AUTO_CLEAN),
                        2 if (256..=302).contains(&y) => Some(ID_RECORD_CURSOR),
                        2 if (350..=390).contains(&y) => Some(ID_SOUND_SYSTEM),
                        2 if (394..=434).contains(&y) => Some(ID_MIC),
                        3 if (266..=314).contains(&y) => Some(ID_SHOW_BORDER),
                        3 if (318..=366).contains(&y) => Some(ID_RECORD_BORDER),
                        3 if (370..=418).contains(&y) => Some(ID_RECORD_BAR),
                        3 if (424..=472).contains(&y) && lx <= (552.0 * s) as i32 => Some(ID_SOUND_EFFECTS),
                        _ => None,
                    }
                })
            });
            if let Some(id) = hit {
                toggle_draft_control(hwnd, id);
                return LRESULT(0);
            }
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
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
                ID_CLEAN_CACHE_NOW => {
                    clean_cache_now(hwnd);
                    return LRESULT(0);
                }
                ID_TEST_SOUND => {
                    sound::play_async(Cue::Start);
                    return LRESULT(0);
                }
                ID_NAV_GENERAL | ID_NAV_HOTKEY | ID_NAV_MEDIA | ID_NAV_OVERLAY => {
                    switch_page(hwnd, (id - ID_NAV_GENERAL) as usize);
                    return LRESULT(0);
                }
                ID_START_CTRL | ID_START_ALT | ID_START_SHIFT | ID_START_WIN => {
                    let bit = match id {
                        ID_START_CTRL => MOD_CONTROL,
                        ID_START_ALT => MOD_ALT,
                        ID_START_SHIFT => MOD_SHIFT,
                        _ => MOD_WIN,
                    };
                    if let Ok(mut g) = UI.lock() {
                        if let Some(st) = g.as_mut() {
                            st.draft.start_mods ^= bit;
                        }
                    }
                    if let Ok(c) = GetDlgItem(Some(hwnd), id) {
                        let _ = InvalidateRect(Some(c), None, false);
                    }
                    return LRESULT(0);
                }
                ID_PAUSE_CTRL | ID_PAUSE_ALT | ID_PAUSE_SHIFT | ID_PAUSE_WIN => {
                    let bit = match id {
                        ID_PAUSE_CTRL => MOD_CONTROL,
                        ID_PAUSE_ALT => MOD_ALT,
                        ID_PAUSE_SHIFT => MOD_SHIFT,
                        _ => MOD_WIN,
                    };
                    if let Ok(mut g) = UI.lock() {
                        if let Some(st) = g.as_mut() {
                            st.draft.pause_mods ^= bit;
                        }
                    }
                    if let Ok(c) = GetDlgItem(Some(hwnd), id) {
                        let _ = InvalidateRect(Some(c), None, false);
                    }
                    return LRESULT(0);
                }
                ID_TARGET_MOUSE | ID_TARGET_ASK | ID_TARGET_LAST => {
                    let mode = match id {
                        ID_TARGET_MOUSE => TargetMode::Mouse,
                        ID_TARGET_ASK => TargetMode::Ask,
                        _ => TargetMode::Last,
                    };
                    if let Ok(mut g) = UI.lock() {
                        if let Some(st) = g.as_mut() {
                            st.draft.target = mode;
                        }
                    }
                    for tid in [ID_TARGET_MOUSE, ID_TARGET_ASK, ID_TARGET_LAST] {
                        if let Ok(c) = GetDlgItem(Some(hwnd), tid) {
                            let _ = InvalidateRect(Some(c), None, false);
                        }
                    }
                    return LRESULT(0);
                }
                ID_AUTOSTART
                | ID_TRIM
                | ID_AUTO_CLEAN
                | ID_RECORD_CURSOR
                | ID_SOUND_SYSTEM
                | ID_MIC
                | ID_SHOW_BORDER
                | ID_RECORD_BORDER
                | ID_RECORD_BAR
                | ID_SOUND_EFFECTS => {
                    toggle_draft_control(hwnd, id);
                    return LRESULT(0);
                }
                ID_RESOLUTION | ID_BITRATE if code == CBN_SELCHANGE => {
                    sync_enabled(hwnd);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return LRESULT(0);
                }
                ID_DIR_EDIT | ID_CUSTOM_W | ID_CUSTOM_H | ID_CUSTOM_BITRATE
                    if code == EN_SETFOCUS || code == EN_KILLFOCUS =>
                {
                    if let Ok(mut g) = UI.lock() {
                        if let Some(st) = g.as_mut() {
                            st.focus_edit = if code == EN_SETFOCUS { Some(id) } else { None };
                        }
                    }
                    let _ = InvalidateRect(Some(hwnd), None, false);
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
                let _ = guard.take();
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, message, wparam, lparam)
}

pub fn dispatch_dialog_message(hwnd: HWND, message: &MSG) -> bool {
    unsafe { IsDialogMessageW(hwnd, message).as_bool() }
}

// ---------------------------------------------------------------------------
// 离线 UI 视觉验收测试（仅在显式设置 RECFRAME_DUMP_PREVIEW_DIR 时写出 BMP）
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn render_combo_mock(canvas: &mut DibCanvas, rect: RECT, text: &str, font: HFONT, enabled: bool) {
        canvas.read_back_pixels();
        let bg = if enabled { ui::INPUT } else { ui::INPUT_DISABLED };
        let border = if enabled { ui::BORDER_STRONG } else { ui::BORDER };
        let fg = if enabled { ui::INK } else { ui::INK_DISABLED };
        canvas.surface.fill_round_rect(
            rect.left as f32,
            rect.top as f32,
            (rect.right - rect.left) as f32,
            (rect.bottom - rect.top) as f32,
            7.0,
            bg,
            1.0,
        );
        canvas.surface.stroke_round_rect(
            rect.left as f32,
            rect.top as f32,
            (rect.right - rect.left) as f32,
            (rect.bottom - rect.top) as f32,
            7.0,
            1.0,
            border,
            1.0,
        );
        let ax = rect.right as f32 - 14.0;
        let ay = (rect.top + rect.bottom) as f32 * 0.5;
        canvas.surface.stroke_segment(ax - 3.5, ay - 1.5, ax, ay + 2.0, 1.4, fg, 0.85);
        canvas.surface.stroke_segment(ax, ay + 2.0, ax + 3.5, ay - 1.5, 1.4, fg, 0.85);
        canvas.flush_pixels();
        canvas.draw_text(
            font,
            text,
            RECT { left: rect.left + 10, top: rect.top, right: rect.right - 22, bottom: rect.bottom },
            fg,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }

    fn render_settings_preview_page(page: usize, settings: &Settings) -> Option<ui::Surface> {
        let dpi = 96;
        let scale = 1.0f32;
        let res = Resources::new(dpi);
        let draft = DraftState::from_settings(settings);
        let mut canvas = DibCanvas::new(WIN_W, WIN_H)?;
        paint_settings_surface(&mut canvas, page, &draft, &res, scale, None, false, false);

        let hdc = canvas.preview_hdc();
        for idx in 0..4 {
            let (text, glyph) = match idx {
                0 => ("常规", GlyphKind::General),
                1 => ("快捷键与目标", GlyphKind::Hotkey),
                2 => ("画面与声音", GlyphKind::Media),
                _ => ("边框与提示", GlyphKind::Frame),
            };
            let y = 72 + idx as i32 * 42;
            ui::draw_button(
                hdc,
                RECT { left: 12, top: y, right: 164, bottom: y + 36 },
                text,
                res.font_btn,
                ButtonStyle::NavItem { active: page == idx, glyph },
                false,
                false,
                false,
                false,
                ui::SIDEBAR,
                scale,
            );
        }
        ui::draw_button(
            hdc,
            RECT { left: 508, top: 500, right: 596, bottom: 534 },
            "取消",
            res.font_btn,
            ButtonStyle::Secondary,
            false,
            false,
            false,
            false,
            ui::CANVAS,
            scale,
        );
        ui::draw_button(
            hdc,
            RECT { left: 608, top: 500, right: 696, bottom: 534 },
            "保存",
            res.font_btn,
            ButtonStyle::Primary,
            false,
            false,
            false,
            false,
            ui::CANVAS,
            scale,
        );

        match page {
            0 => {
                canvas.draw_text(
                    res.font_body,
                    &settings.output_dir.to_string_lossy(),
                    RECT { left: 224, top: 151, right: 588, bottom: 169 },
                    ui::INK,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
                ui::draw_button(hdc, RECT { left: 604, top: 144, right: 680, bottom: 176 }, "浏览…", res.font_btn, ButtonStyle::Secondary, false, false, false, false, ui::CARD, scale);
                ui::draw_toggle(hdc, RECT { left: 634, top: 276, right: 680, bottom: 304 }, draft.autostart, false, false, false, ui::CARD, scale);
                ui::draw_toggle(hdc, RECT { left: 634, top: 334, right: 680, bottom: 362 }, draft.trim_memory, false, false, false, ui::CARD, scale);
                ui::draw_button(hdc, RECT { left: 546, top: 390, right: 622, bottom: 418 }, "清理缓存", res.font_btn, ButtonStyle::Secondary, false, false, false, false, ui::CARD, scale);
                ui::draw_toggle(hdc, RECT { left: 634, top: 390, right: 680, bottom: 418 }, draft.auto_clean_cache, false, false, false, ui::CARD, scale);
            }
            1 => {
                render_combo_mock(&mut canvas, RECT { left: 300, top: 120, right: 408, bottom: 148 }, "PrtSc", res.font_body, true);
                render_combo_mock(&mut canvas, RECT { left: 300, top: 158, right: 408, bottom: 186 }, "PrtSc", res.font_body, true);
                render_combo_mock(&mut canvas, RECT { left: 576, top: 396, right: 680, bottom: 424 }, "关闭", res.font_body, true);
                for (i, (label, bit)) in [("Ctrl", MOD_CONTROL), ("Alt", MOD_ALT), ("Shift", MOD_SHIFT), ("Win", MOD_WIN)].iter().enumerate() {
                    let x = 416 + i as i32 * 66;
                    ui::draw_button(hdc, RECT { left: x, top: 120, right: x + 60, bottom: 148 }, label, res.font_btn, ButtonStyle::PillToggle { active: draft.start_mods & bit != 0 }, false, false, false, false, ui::CARD, scale);
                    ui::draw_button(hdc, RECT { left: x, top: 158, right: x + 60, bottom: 186 }, label, res.font_btn, ButtonStyle::PillToggle { active: draft.pause_mods & bit != 0 }, false, false, false, false, ui::CARD, scale);
                }
                for (i, (mode, glyph, title, sub)) in [
                    (TargetMode::Mouse, GlyphKind::Monitor, "鼠标所在显示器", "自动录光标所在屏幕"),
                    (TargetMode::Ask, GlyphKind::TargetAsk, "每次询问", "选显示器、窗口或框选"),
                    (TargetMode::Last, GlyphKind::TargetLast, "沿用上次目标", "复用上次显示器或区域"),
                ]
                .iter()
                .enumerate()
                {
                    let x = 216 + i as i32 * 158;
                    ui::draw_target_card(hdc, RECT { left: x, top: 288, right: x + 148, bottom: 372 }, *glyph, title, sub, res.font_btn, res.font_sub, draft.target == *mode, false, false, false, ui::CARD, scale);
                }
            }
            2 => {
                render_combo_mock(&mut canvas, RECT { left: 266, top: 118, right: 440, bottom: 146 }, "60 FPS", res.font_body, true);
                render_combo_mock(&mut canvas, RECT { left: 508, top: 118, right: 680, bottom: 146 }, "原生分辨率", res.font_body, true);
                render_combo_mock(&mut canvas, RECT { left: 304, top: 192, right: 438, bottom: 220 }, "自动", res.font_body, true);
                render_combo_mock(&mut canvas, RECT { left: 304, top: 438, right: 680, bottom: 466 }, "系统默认麦克风", res.font_body, draft.record_microphone);
                canvas.draw_text(res.font_body, "1920", RECT { left: 312, top: 159, right: 372, bottom: 177 }, ui::INK_DISABLED, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                canvas.draw_text(res.font_body, "1080", RECT { left: 408, top: 159, right: 468, bottom: 177 }, ui::INK_DISABLED, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                canvas.draw_text(res.font_body, "20", RECT { left: 456, top: 197, right: 510, bottom: 215 }, ui::INK_DISABLED, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                ui::draw_toggle(hdc, RECT { left: 634, top: 266, right: 680, bottom: 294 }, draft.record_cursor, false, false, false, ui::CARD, scale);
                ui::draw_toggle(hdc, RECT { left: 634, top: 356, right: 680, bottom: 384 }, draft.record_system_audio, false, false, false, ui::CARD, scale);
                ui::draw_toggle(hdc, RECT { left: 634, top: 402, right: 680, bottom: 430 }, draft.record_microphone, false, false, false, ui::CARD, scale);
            }
            _ => {
                ui::draw_toggle(hdc, RECT { left: 634, top: 276, right: 680, bottom: 304 }, draft.show_border, false, false, false, ui::CARD, scale);
                ui::draw_toggle(hdc, RECT { left: 634, top: 328, right: 680, bottom: 356 }, draft.record_border, false, !draft.show_border, false, ui::CARD, scale);
                ui::draw_toggle(hdc, RECT { left: 634, top: 380, right: 680, bottom: 408 }, draft.record_control_bar, false, !draft.show_border, false, ui::CARD, scale);
                ui::draw_button(hdc, RECT { left: 562, top: 434, right: 622, bottom: 462 }, "试听", res.font_btn, ButtonStyle::Secondary, false, false, false, false, ui::CARD, scale);
                ui::draw_toggle(hdc, RECT { left: 634, top: 434, right: 680, bottom: 462 }, draft.sound_effects, false, false, false, ui::CARD, scale);
            }
        }

        canvas.read_back_pixels();
        Some(ui::Surface {
            width: canvas.surface.width,
            height: canvas.surface.height,
            pixels: canvas.surface.pixels.clone(),
        })
    }

    #[test]
    #[ignore]
    fn dump_ui_previews() {
        let Some(dir) = std::env::var_os("RECFRAME_DUMP_PREVIEW_DIR") else {
            return;
        };
        let out = PathBuf::from(dir);
        let settings = Settings::default();
        for page in 0..4 {
            if let Some(surface) = render_settings_preview_page(page, &settings) {
                ui::save_surface_bmp(&out.join(format!("settings_page_{page}.bmp")), &surface).unwrap();
            }
        }
    }
}
