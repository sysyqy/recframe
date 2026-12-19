//! 原生 Win32 现代化设置窗口：暖纸浅色双缓冲画布、左侧分栏、圆角卡片、自绘开关与即时预览。

use std::ffi::c_void;
use std::sync::Mutex;

use recframe_core::log;
use recframe_core::settings::{
    BitrateMode, FpsMode, KeyCombo, ResolutionMode, Settings, TargetMode, VideoCodec, BITRATE_CHOICES, FPS_CHOICES,
    MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, RESOLUTION_CHOICES,
};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateRoundRectRgn, CreateSolidBrush, DeleteObject, EndPaint, InvalidateRect, RedrawWindow, ScreenToClient, SetBkColor, SetTextColor, SetWindowRgn, UpdateWindow,
    RDW_INVALIDATE, RDW_ALLCHILDREN, RDW_UPDATENOW,
    DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER, HBRUSH, HDC, HFONT, HGDIOBJ, PAINTSTRUCT,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED, ODT_COMBOBOX};
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetKeyState, IsWindowEnabled, RegisterHotKey, TrackMouseEvent, UnregisterHotKey,
    HOT_KEY_MODIFIERS, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE,
    VK_HOME, VK_INSERT, VK_LEFT, VK_MENU, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB,
    VK_UP, VK_LWIN, VK_RWIN,
};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, IShellItem, ShellExecuteW, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST,
    FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, GetClientRect, GetDlgItem, GetSystemMetrics,
    GetWindowTextLengthW, GetWindowTextW, IsDialogMessageW, KillTimer, LoadCursorW, MessageBoxW, RegisterClassExW,
    SendMessageW, SetCursor, SetForegroundWindow, SetTimer, SetWindowPos, SetWindowTextW, ShowWindow, BS_OWNERDRAW,
    CBN_SELCHANGE, CB_ADDSTRING, CB_GETCURSEL, CB_GETLBTEXT, CB_GETLBTEXTLEN, CB_SETCURSEL, DC_HASDEFID, DM_GETDEFID, DM_SETDEFID, EN_KILLFOCUS,
    EN_CHANGE, EN_SETFOCUS, ES_AUTOHSCROLL, HICON, HMENU, IDC_ARROW, IDC_HAND, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MSG,
    SM_CXICON, SM_CXSMICON, SWP_NOZORDER, SW_HIDE, SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_COMMAND,
    CBS_HASSTRINGS, CBS_OWNERDRAWFIXED, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
    WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_NCHITTEST, WM_PAINT,
    WM_KEYDOWN, WM_SETCURSOR, WM_SETFONT, WM_SYSKEYDOWN, WM_TIMER, WNDCLASSEXW, WS_POPUP, WS_CHILD, WS_MINIMIZEBOX,
    WS_TABSTOP, WS_VISIBLE, WS_VSCROLL, HTCLIENT, HTCAPTION,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOACTIVATE, SWP_NOREDRAW, SWP_HIDEWINDOW, SWP_SHOWWINDOW,
};

use crate::audio;
use crate::recorder;
use crate::sound::{self, Cue};
use crate::ui::{self, ButtonStyle, DibCanvas, GlyphKind};
use crate::win::wide;

const SETTINGS_CLASS: &str = "RECFrameSettings";
const WM_MOUSELEAVE: u32 = 0x02A3;

const TIMER_ANIM: usize = 0x51;
const HOTKEY_PROBE_ID: i32 = 0x7FFE;
const ANIM_FRAME_MS: u32 = 16;
const WIN_W: i32 = 688;
const WIN_H: i32 = 560;
const SIDEBAR_W: i32 = 168;

const ID_BRAND: i32 = 1999;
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
const ID_COUNTDOWN_EDIT: i32 = 1202;
const ID_HOLD_STOP: i32 = 1203;
const ID_CAPTURE_START: i32 = 1210;
const ID_CAPTURE_PAUSE: i32 = 1211;
const ID_FPS: i32 = 1301;
const ID_RESOLUTION: i32 = 1310;
const ID_CUSTOM_W: i32 = 1311;
const ID_CUSTOM_H: i32 = 1312;
const ID_BITRATE: i32 = 1320;
const ID_CUSTOM_BITRATE: i32 = 1321;
const ID_CODEC: i32 = 1325;
const ID_RECORD_CURSOR: i32 = 1330;
const ID_SOUND_SYSTEM: i32 = 1401;
const ID_MIC: i32 = 1402;
const ID_MIC_DEVICE: i32 = 1403;
const ID_SHOW_BORDER: i32 = 1501;
const ID_RECORD_BORDER: i32 = 1502;
const ID_RECORD_BAR: i32 = 1503;
const ID_SOUND_EFFECTS: i32 = 1504;
const ID_BORDER_WIDTH: i32 = 1506;
const ID_SOUND_STYLE: i32 = 1507;
const ID_AUTOSTART: i32 = 1601;
const ID_TRIM: i32 = 1602;
const ID_AUTO_CLEAN: i32 = 1603;
const ID_CLEAN_CACHE_NOW: i32 = 1604;
const ID_COPY_PATH: i32 = 1605;
const ID_NOTIFY_SAVED: i32 = 1606;
const ID_AUTO_UPDATE: i32 = 1607;
const ID_CHECK_UPDATE: i32 = 1608;
const ID_IMPORT_CONFIG: i32 = 1609;
const ID_CLOSE_WINDOW: i32 = 1610;

#[derive(Clone)]
struct DraftState {
    target: TargetMode,
    countdown_on: bool,
    start_mods: u32,
    pause_mods: u32,
    start_key: u32,
    pause_key: u32,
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
    copy_path: bool,
    notify_saved: bool,
    auto_update: bool,
    hold_stop_ms: u32,
    border_width: recframe_core::settings::BorderWidth,
    sound_style: recframe_core::settings::SoundStyle,
    last_target_text: String,
    bitrate_hint: String,
    key_hint: String,
}

impl DraftState {
    fn from_settings(s: &Settings) -> Self {
        let last_target_text = match s.last_target {
            Some(saved) => format!("上次目标：{}", saved.describe()),
            None => "上次目标：还没有记录".to_string(),
        };
        Self {
            target: s.target,
            countdown_on: s.countdown_seconds > 0,
            start_mods: s.start_stop.modifiers & (MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_WIN),
            pause_mods: s.pause_resume.modifiers & (MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_WIN),
            start_key: s.start_stop.key,
            pause_key: s.pause_resume.key,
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
            copy_path: s.copy_path,
            notify_saved: s.notify_saved,
            auto_update: s.auto_update,
            hold_stop_ms: if recframe_core::settings::HOLD_STOP_CHOICES.contains(&s.hold_stop_ms) {
                s.hold_stop_ms
            } else if s.hold_stop_ms > 0 {
                recframe_core::settings::HOLD_STOP_DEFAULT_MS
            } else {
                0
            },
            border_width: s.border_width,
            sound_style: s.sound_style,
            last_target_text,
            bitrate_hint: format_volume_hint(s.bitrate, s.resolution, s.fps.requested(60), s.codec),
            key_hint: String::new(),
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
                font_brand: ui::make_font(dpi, 15.0, 600, false),
                font_page_title: ui::make_font(dpi, 20.0, 600, false),
                font_card_title: ui::make_font(dpi, 13.5, 600, false),
                font_body: ui::make_font(dpi, 13.0, 400, false),
                font_sub: ui::make_font(dpi, 11.5, 400, false),
                font_btn: ui::make_font(dpi, 12.5, 500, false),
                brush_input: CreateSolidBrush(ui::colorref(ui::INPUT)),
                brush_input_disabled: CreateSolidBrush(ui::colorref(ui::INPUT_DISABLED)),
                icon_small: ui::create_brand_icon(GetSystemMetrics(SM_CXSMICON).max(16), ui::BRAND_IDLE, false),
                icon_big: ui::create_brand_icon(GetSystemMetrics(SM_CXICON).max(32), ui::BRAND_IDLE, false),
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
    /// 开关动画进度（0..1），按控件 id 记录当前值和目标值。
    toggle_anim: std::collections::HashMap<i32, (f32, f32)>,
    /// 正在等待用户按键的快捷键槽（ID_CAPTURE_START / ID_CAPTURE_PAUSE）。
    capture_slot: Option<i32>,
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

        // 无原生标题栏：顶部 46 像素由自绘页面标题和右上角关闭按钮接管，拖动走 WM_NCHITTEST。
        let style = WS_POPUP | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let title = wide("RECFrame");
        let work = ui::monitor_work_rect_under_cursor();
        // WS_EX_COMPOSITED 把父窗口和所有子控件合成一次再上屏，切页或后台刷新时不再一层层闪。
        let ex_style = WINDOW_EX_STYLE(0x0200_0000 | 0x00040000); // WS_EX_COMPOSITED | WS_EX_APPWINDOW
        let hwnd = match CreateWindowExW(
            ex_style,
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
        let _ = AdjustWindowRectExForDpi(&mut frame, style, false, ex_style, dpi as u32);
        let win_w = frame.right - frame.left;
        let win_h = frame.bottom - frame.top;
        let x = work.left + ((work.right - work.left - win_w) / 2).max(0);
        let y = work.top + ((work.bottom - work.top - win_h) / 2).max(0);
        let _ = SetWindowPos(hwnd, None, x, y, win_w, win_h, SWP_NOZORDER);

        ui::apply_window_chrome(hwnd);
        let res = Resources::new(dpi);
        ui::set_window_icons(hwnd, res.icon_small, res.icon_big);

        let instance = Some(HINSTANCE(module.0));
        let owner_btn = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_CLIPSIBLINGS | WINDOW_STYLE(BS_OWNERDRAW as u32);
        let combo_style = WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | WS_VSCROLL
            | WS_CLIPSIBLINGS
            | WINDOW_STYLE(windows::Win32::UI::WindowsAndMessaging::CBS_DROPDOWNLIST as u32)
            | WINDOW_STYLE(CBS_OWNERDRAWFIXED as u32)
            | WINDOW_STYLE(CBS_HASSTRINGS as u32);
        let edit_style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_CLIPSIBLINGS | WINDOW_STYLE(ES_AUTOHSCROLL as u32);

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
            if (class == "COMBOBOX" || class == "EDIT") && !control.0.is_null() {
                // 原生下拉框和输入框默认是直角方框，这里给窗口本身加圆角区域，边缘不再割手。
                let mut rc = RECT::default();
                let _ = GetClientRect(control, &mut rc);
                let (cw, ch) = if class == "COMBOBOX" && rc.bottom > 60 {
                    // 下拉框的窗口高度包含展开列表，圆角区域按收起时的高度算。
                    (rc.right, s(28))
                } else {
                    (rc.right, rc.bottom)
                };
                let r = s(8) * 2;
                let rgn = CreateRoundRectRgn(0, 0, cw + 1, ch + 1, r, r);
                if !rgn.0.is_null() {
                    let _ = SetWindowRgn(control, Some(rgn), true);
                }
            }
            control
        };

        // 左上角品牌：点击打开产品官网
        add("BUTTON", "", owner_btn, 8, 8, 150, 52, ID_BRAND, res.font_brand);
        // 左侧导航
        for (idx, text) in ["常规", "快捷键与目标", "画面与声音", "取景与提示"].iter().enumerate() {
            add("BUTTON", text, owner_btn, 12, 70 + idx as i32 * 42, 144, 36, ID_NAV_GENERAL + idx as i32, res.font_btn);
        }

        // 页 0：常规
        add("EDIT", &current.output_dir.to_string_lossy(), edit_style, 218, 121, 328, 18, ID_DIR_EDIT, res.font_body);
        add("BUTTON", "浏览…", owner_btn, 566, 114, 78, 32, ID_BROWSE, res.font_btn);
        add("BUTTON", "", owner_btn, 598, 196, 46, 28, ID_AUTOSTART, res.font_btn);
        add("BUTTON", "", owner_btn, 598, 248, 46, 28, ID_TRIM, res.font_btn);
        add("BUTTON", "清理缓存", owner_btn, 510, 300, 76, 28, ID_CLEAN_CACHE_NOW, res.font_btn);
        add("BUTTON", "", owner_btn, 598, 300, 46, 28, ID_AUTO_CLEAN, res.font_btn);
        add("BUTTON", "", owner_btn, 598, 352, 46, 28, ID_COPY_PATH, res.font_btn);
        add("BUTTON", "", owner_btn, 598, 404, 46, 28, ID_NOTIFY_SAVED, res.font_btn);
        add("BUTTON", "检查更新", owner_btn, 492, 456, 92, 28, ID_CHECK_UPDATE, res.font_btn);
        add("BUTTON", "", owner_btn, 598, 456, 46, 28, ID_AUTO_UPDATE, res.font_btn);

        // 页 1：快捷键与目标
        add("BUTTON", "", owner_btn, 292, 102, 104, 28, ID_KEY_START, res.font_btn);
        for (i, (id, text)) in [(ID_START_CTRL, "Ctrl"), (ID_START_ALT, "Alt"), (ID_START_SHIFT, "Shift"), (ID_START_WIN, "Win")].iter().enumerate() {
            add("BUTTON", text, owner_btn, 406 + i as i32 * 61, 102, 55, 28, *id, res.font_btn);
        }
        add("BUTTON", "", owner_btn, 292, 140, 104, 28, ID_KEY_PAUSE, res.font_btn);
        for (i, (id, text)) in [(ID_PAUSE_CTRL, "Ctrl"), (ID_PAUSE_ALT, "Alt"), (ID_PAUSE_SHIFT, "Shift"), (ID_PAUSE_WIN, "Win")].iter().enumerate() {
            add("BUTTON", text, owner_btn, 406 + i as i32 * 61, 140, 55, 28, *id, res.font_btn);
        }
        add("BUTTON", "", owner_btn, 210, 244, 138, 78, ID_TARGET_MOUSE, res.font_btn);
        add("BUTTON", "", owner_btn, 359, 244, 138, 78, ID_TARGET_ASK, res.font_btn);
        add("BUTTON", "", owner_btn, 508, 244, 138, 78, ID_TARGET_LAST, res.font_btn);
        add("BUTTON", "", owner_btn, 536, 338, 76, 28, ID_COUNTDOWN, res.font_btn);
        add("EDIT", "", edit_style, 618, 343, 44, 18, ID_COUNTDOWN_EDIT, res.font_body);
        add("BUTTON", "按一下", owner_btn, 536, 398, 108, 28, ID_HOLD_STOP, res.font_btn);

        // 页 2：画面与声音
        let fps = add("COMBOBOX", "", combo_style, 254, 98, 164, 220, ID_FPS, res.font_body);
        for v in FPS_CHOICES {
            add_combo_item(fps, &format!("{v} FPS"));
        }
        add_combo_item(fps, "跟随显示器刷新率");
        let res_combo = add("COMBOBOX", "", combo_style, 482, 98, 162, 220, ID_RESOLUTION, res.font_body);
        add_combo_item(res_combo, "原生分辨率");
        for h in RESOLUTION_CHOICES {
            add_combo_item(res_combo, &format!("{h}p"));
        }
        add_combo_item(res_combo, "自定义（上限）");
        add("EDIT", "", edit_style, 300, 139, 54, 18, ID_CUSTOM_W, res.font_body);
        add("EDIT", "", edit_style, 396, 139, 54, 18, ID_CUSTOM_H, res.font_body);

        let codec_combo = add("COMBOBOX", "", combo_style, 292, 170, 186, 160, ID_CODEC, res.font_body);
        add_combo_item(codec_combo, VideoCodec::H264.describe());
        add_combo_item(codec_combo, VideoCodec::Hevc.describe());
        add("BUTTON", "", owner_btn, 598, 170, 46, 28, ID_RECORD_CURSOR, res.font_btn);

        let bitrate = add("COMBOBOX", "", combo_style, 292, 206, 156, 220, ID_BITRATE, res.font_body);
        add_combo_item(bitrate, "智能画质（推荐）");
        for mbps in BITRATE_CHOICES {
            add_combo_item(bitrate, &format!("{mbps} Mbps"));
        }
        add_combo_item(bitrate, "自定义");
        add("EDIT", "", edit_style, 466, 211, 50, 18, ID_CUSTOM_BITRATE, res.font_body);

        add("BUTTON", "", owner_btn, 598, 280, 46, 28, ID_SOUND_SYSTEM, res.font_btn);
        add("BUTTON", "", owner_btn, 598, 322, 46, 28, ID_MIC, res.font_btn);
        let mics = audio::microphones();
        let mic_combo = add("COMBOBOX", "", combo_style, 292, 364, 352, 240, ID_MIC_DEVICE, res.font_body);
        add_combo_item(mic_combo, "系统默认麦克风");
        let mut mic_ids = vec![String::new()];
        for device in &mics {
            add_combo_item(mic_combo, &device.name);
            mic_ids.push(device.id.clone());
        }

        // 页 3：取景与提示
        add("BUTTON", "", owner_btn, 598, 218, 46, 28, ID_SHOW_BORDER, res.font_btn);
        add("BUTTON", "", owner_btn, 598, 266, 46, 28, ID_RECORD_BORDER, res.font_btn);
        add("BUTTON", "", owner_btn, 598, 314, 46, 28, ID_RECORD_BAR, res.font_btn);
        add("BUTTON", "", owner_btn, 598, 362, 46, 28, ID_SOUND_EFFECTS, res.font_btn);
        add("BUTTON", "", owner_btn, 500, 416, 144, 28, ID_BORDER_WIDTH, res.font_btn);
        add("BUTTON", "", owner_btn, 470, 464, 174, 28, ID_SOUND_STYLE, res.font_btn);

        // 无边框窗口自己画关闭按钮，底栏左侧放导入配置。
        add("BUTTON", "", owner_btn, 632, 16, 30, 28, ID_CLOSE_WINDOW, res.font_btn);
        add("BUTTON", "导入配置", owner_btn, 192, 516, 88, 32, ID_IMPORT_CONFIG, res.font_btn);
        // 底栏按钮
        add("BUTTON", "取消", owner_btn, 476, 516, 88, 32, 2, res.font_btn);
        add("BUTTON", "保存", owner_btn, 576, 516, 88, 32, 1, res.font_btn);
        let _ = SendMessageW(hwnd, DM_SETDEFID, Some(WPARAM(1)), Some(LPARAM(0)));

        let page_controls = [
            vec![
                ID_DIR_EDIT, ID_BROWSE, ID_AUTOSTART, ID_TRIM, ID_AUTO_CLEAN, ID_CLEAN_CACHE_NOW,
                ID_COPY_PATH, ID_NOTIFY_SAVED, ID_AUTO_UPDATE, ID_CHECK_UPDATE,
            ],
            vec![
                ID_KEY_START, ID_START_CTRL, ID_START_ALT, ID_START_SHIFT, ID_START_WIN,
                ID_KEY_PAUSE, ID_PAUSE_CTRL, ID_PAUSE_ALT, ID_PAUSE_SHIFT, ID_PAUSE_WIN,
                ID_TARGET_MOUSE, ID_TARGET_ASK, ID_TARGET_LAST, ID_COUNTDOWN, ID_COUNTDOWN_EDIT, ID_HOLD_STOP,
            ],
            vec![
                ID_FPS, ID_RESOLUTION, ID_CUSTOM_W, ID_CUSTOM_H, ID_CODEC, ID_BITRATE, ID_CUSTOM_BITRATE,
                ID_RECORD_CURSOR, ID_SOUND_SYSTEM, ID_MIC, ID_MIC_DEVICE,
            ],
            vec![
                ID_SHOW_BORDER, ID_RECORD_BORDER, ID_RECORD_BAR, ID_SOUND_EFFECTS,
                ID_BORDER_WIDTH, ID_SOUND_STYLE,
            ],
        ];
        let owner_draw_ids = vec![
            ID_BRAND, ID_NAV_GENERAL, ID_NAV_HOTKEY, ID_NAV_MEDIA, ID_NAV_OVERLAY,
            ID_BROWSE, ID_AUTOSTART, ID_TRIM, ID_AUTO_CLEAN, ID_CLEAN_CACHE_NOW,
            ID_KEY_START, ID_START_CTRL, ID_START_ALT, ID_START_SHIFT, ID_START_WIN,
            ID_KEY_PAUSE, ID_PAUSE_CTRL, ID_PAUSE_ALT, ID_PAUSE_SHIFT, ID_PAUSE_WIN,
            ID_TARGET_MOUSE, ID_TARGET_ASK, ID_TARGET_LAST,
            ID_RECORD_CURSOR, ID_SOUND_SYSTEM, ID_MIC,
            ID_SHOW_BORDER, ID_RECORD_BORDER, ID_RECORD_BAR, ID_SOUND_EFFECTS, ID_CHECK_UPDATE,
            ID_HOLD_STOP, ID_COPY_PATH, ID_NOTIFY_SAVED, ID_AUTO_UPDATE, ID_BORDER_WIDTH, ID_SOUND_STYLE,
            ID_IMPORT_CONFIG, ID_CLOSE_WINDOW, 1, 2,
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
                toggle_anim: std::collections::HashMap::new(),
                capture_slot: None,
            });
        }

        populate(hwnd, current);
        apply_page_visibility(hwnd, 0);
        sync_enabled(hwnd);
        refresh_hints(hwnd);

        let _ = SetTimer(Some(hwnd), TIMER_ANIM, ANIM_FRAME_MS, None);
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
    let secs = if settings.countdown_seconds > 0 { settings.countdown_seconds } else { 5 };
    set_edit(hwnd, ID_COUNTDOWN_EDIT, &secs.to_string());

    let fps_index = match settings.fps {
        FpsMode::FollowRefresh => FPS_CHOICES.len() as i32,
        FpsMode::Fixed(fps) => FPS_CHOICES.iter().position(|v| *v == fps).map(|p| p as i32).unwrap_or(1),
    };
    set_combo(hwnd, ID_FPS, fps_index);

    let (res_index, custom_w, custom_h) = match settings.resolution {
        ResolutionMode::Native => (0, 1920, 1080),
        ResolutionMode::Height(h) => (
            RESOLUTION_CHOICES.iter().position(|v| *v == h).map(|p| (p + 1) as i32).unwrap_or(0),
            1920,
            1080,
        ),
        ResolutionMode::Custom { max_width, max_height } => (RESOLUTION_CHOICES.len() as i32 + 1, max_width, max_height),
    };
    set_combo(hwnd, ID_RESOLUTION, res_index);
    set_edit(hwnd, ID_CUSTOM_W, &custom_w.to_string());
    set_edit(hwnd, ID_CUSTOM_H, &custom_h.to_string());

    set_combo(hwnd, ID_CODEC, if settings.codec == VideoCodec::Hevc { 1 } else { 0 });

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

unsafe fn set_ctrl_enabled(hwnd: HWND, id: i32, enabled: bool) {
    if let Ok(ctrl) = GetDlgItem(Some(hwnd), id) {
        if IsWindowEnabled(ctrl).as_bool() != enabled {
            let _ = EnableWindow(ctrl, enabled);
            let _ = InvalidateRect(Some(ctrl), None, false);
        }
    }
}

unsafe fn sync_enabled(hwnd: HWND) {
    let countdown_on = UI.lock().ok().and_then(|g| g.as_ref().map(|s| s.draft.countdown_on)).unwrap_or(false);
    set_ctrl_enabled(hwnd, ID_COUNTDOWN_EDIT, countdown_on);
    let custom_res = get_combo(hwnd, ID_RESOLUTION) == (RESOLUTION_CHOICES.len() as i32 + 1);
    let custom_br = get_combo(hwnd, ID_BITRATE) == (BITRATE_CHOICES.len() as i32 + 1);
    let (mic_on, border_on) = UI
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| (s.draft.record_microphone, s.draft.show_border)))
        .unwrap_or((false, true));

    set_ctrl_enabled(hwnd, ID_CUSTOM_W, custom_res);
    set_ctrl_enabled(hwnd, ID_CUSTOM_H, custom_res);
    set_ctrl_enabled(hwnd, ID_CUSTOM_BITRATE, custom_br);
    set_ctrl_enabled(hwnd, ID_MIC_DEVICE, mic_on);
    set_ctrl_enabled(hwnd, ID_RECORD_BORDER, border_on);
    set_ctrl_enabled(hwnd, ID_RECORD_BAR, border_on);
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
        // 所有子控件一起换可见性，禁用逐控件重绘，最后整窗一次性刷新，
        // 切页和后台状态下不会出现按钮一个个闪现。
        let groups = UI
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|s| s.page_controls.clone()))
            .unwrap_or_default();
        let base = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW;
        for (p, ids) in groups.iter().enumerate() {
            let flags = if p == new_page { base | SWP_SHOWWINDOW } else { base | SWP_HIDEWINDOW };
            for &id in ids {
                if let Ok(ctrl) = GetDlgItem(Some(hwnd), id) {
                    let _ = SetWindowPos(ctrl, None, 0, 0, 0, 0, flags);
                }
            }
        }
        sync_enabled(hwnd);
        if let Ok(mut g) = UI.lock() {
            if let Some(st) = g.as_mut() {
                st.draft.key_hint = String::new();
            }
        }
        refresh_hints_without_paint(hwnd);
        let _ = RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW);
    }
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
        // CB_GETCURSEL 在没有选中项时返回 CB_ERR(-1)，统一当成第 0 项，避免后面算出负数下标。
        .map(|control| (SendMessageW(control, CB_GETCURSEL, Some(WPARAM(0)), Some(LPARAM(0))).0 as i32).max(0))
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

    // 中性现代深色监看器预览窗
    let sx = 210.0 * s;
    let sy = 76.0 * s;
    let sw = 216.0 * s;
    let sh = 104.0 * s;
    canvas.surface.fill_round_rect(sx, sy, sw, sh, 8.0 * s, (20, 23, 29), 1.0);
    canvas.surface.fill_round_rect(sx + 18.0 * s, sy + 20.0 * s, 118.0 * s, 64.0 * s, 5.0 * s, (35, 39, 48), 1.0);
    canvas.surface.fill_round_rect(sx + 28.0 * s, sy + 30.0 * s, 48.0 * s, 5.0 * s, 2.5 * s, (88, 96, 112), 1.0);
    canvas.surface.fill_round_rect(sx + 28.0 * s, sy + 42.0 * s, 88.0 * s, 4.0 * s, 2.0 * s, (62, 69, 82), 1.0);
    canvas.surface.fill_round_rect(sx + 28.0 * s, sy + 52.0 * s, 68.0 * s, 4.0 * s, 2.0 * s, (62, 69, 82), 1.0);

    let cine_red = (232, 36, 44);
    if draft.show_border {
        // 纯粹 Sony 电影机直角红框长方形（无圆角、无花哨角标）
        let bx = sx + 4.0 * s;
        let by = sy + 4.0 * s;
        let bw = sw - 8.0 * s;
        let bh = sh - 8.0 * s;
        let t = (2.6 * s).max(2.0);
        canvas.surface.fill_rect(bx, by, bw, t, cine_red, 0.96);
        canvas.surface.fill_rect(bx, by + bh - t, bw, t, cine_red, 0.96);
        canvas.surface.fill_rect(bx, by, t, bh, cine_red, 0.96);
        canvas.surface.fill_rect(bx + bw - t, by, t, bh, cine_red, 0.96);

        // 右上角 Tally 迷你时间码药丸
        let pill_w = 56.0 * s;
        let pill_h = 16.0 * s;
        let px = bx + bw - pill_w - 8.0 * s;
        let py = by + 8.0 * s;
        canvas.surface.fill_round_rect(px, py, pill_w, pill_h, pill_h * 0.5, (14, 16, 20), 0.9);
        canvas.surface.fill_circle(px + 8.0 * s, py + pill_h * 0.5, 2.5 * s, cine_red, 1.0);
        canvas.surface.fill_round_rect(px + 14.0 * s, py + 6.0 * s, 14.0 * s, 3.8 * s, 1.9 * s, (245, 246, 248), 0.9);
        canvas.surface.fill_round_rect(px + 33.0 * s, py + 6.0 * s, 17.0 * s, 3.8 * s, 1.9 * s, (180, 186, 198), 0.85);
    }

    let border_dot = if !draft.show_border {
        ui::INK_DISABLED
    } else if draft.record_border {
        cine_red
    } else {
        ui::ACCENT
    };
    let bar_dot = if !draft.show_border {
        ui::INK_DISABLED
    } else if draft.record_control_bar {
        cine_red
    } else {
        ui::ACCENT
    };
    let sound_dot = if draft.sound_effects { ui::ACCENT } else { ui::INK_DISABLED };
    canvas.surface.fill_circle(452.0 * s, 102.0 * s, 4.0 * s, border_dot, 1.0);
    canvas.surface.fill_circle(452.0 * s, 128.0 * s, 4.0 * s, bar_dot, 1.0);
    canvas.surface.fill_circle(452.0 * s, 154.0 * s, 4.0 * s, sound_dot, 1.0);

    canvas.flush_pixels();

    let border_desc = if !draft.show_border {
        "取景红框：关闭"
    } else if draft.record_border {
        "取景红框：录入视频"
    } else {
        "取景红框：仅监看"
    };
    let bar_desc = if !draft.show_border {
        "时间码：关闭"
    } else if draft.record_control_bar {
        "时间码：录入视频"
    } else {
        "时间码：仅监看"
    };
    let sound_desc = if draft.sound_effects {
        "提示音效：开启"
    } else {
        "提示音效：关闭"
    };

    canvas.draw_text(
        res.font_body,
        border_desc,
        RECT { left: si(464), top: si(91), right: si(646), bottom: si(113) },
        ui::INK,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    canvas.draw_text(
        res.font_body,
        bar_desc,
        RECT { left: si(464), top: si(117), right: si(646), bottom: si(139) },
        ui::INK,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    canvas.draw_text(
        res.font_body,
        sound_desc,
        RECT { left: si(464), top: si(143), right: si(646), bottom: si(165) },
        ui::INK,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
}


const SITE_URL: &str = "https://sysyqy.github.io/recframe/";

fn format_volume_hint(bitrate: BitrateMode, resolution: ResolutionMode, fps: u32, codec: VideoCodec) -> String {
    // 以 16:9 为基准估算输出像素，仅用于设置页每分钟体积预估。
    let (w, h) = match resolution {
        ResolutionMode::Native => (1920u32, 1080u32),
        ResolutionMode::Height(v) => {
            let hh = v.min(4320).max(240);
            ((hh as u64 * 16 / 9) as u32 & !1, hh & !1)
        }
        ResolutionMode::Custom { max_width, max_height } => (max_width, max_height),
    };
    let bps = bitrate.target_bps(w.max(2), h.max(2), fps.max(1)) as f64;
    // 编码器封装与音频开销约 4%，HEVC 同码率下体积按 0.55 估算。
    let codec_factor = if codec == VideoCodec::Hevc { 0.55 } else { 1.0 };
    let mb_per_min = bps * 60.0 / 8.0 / 1_000_000.0 * codec_factor + 1.44;
    if mb_per_min >= 100.0 {
        format!("约 {mb_per_min:.0} MB/分钟")
    } else {
        format!("约 {mb_per_min:.1} MB/分钟")
    }
}

unsafe fn resolution_from_combo(idx: i32, hwnd: HWND) -> Option<ResolutionMode> {
    if idx >= 1 && (idx as usize) <= RESOLUTION_CHOICES.len() {
        Some(ResolutionMode::Height(RESOLUTION_CHOICES[(idx - 1) as usize]))
    } else if idx == RESOLUTION_CHOICES.len() as i32 + 1 {
        let w = get_text(hwnd, ID_CUSTOM_W).parse::<u32>().unwrap_or(1920).clamp(320, 16384);
        let h = get_text(hwnd, ID_CUSTOM_H).parse::<u32>().unwrap_or(1080).clamp(240, 16384);
        Some(ResolutionMode::Custom { max_width: w, max_height: h })
    } else {
        None
    }
}

unsafe fn current_output_hint(hwnd: HWND) -> String {
    let fps_idx = get_combo(hwnd, ID_FPS);
    let fps = if fps_idx >= 0 && (fps_idx as usize) < FPS_CHOICES.len() {
        FPS_CHOICES[fps_idx as usize]
    } else {
        60
    };
    let resolution = resolution_from_combo(get_combo(hwnd, ID_RESOLUTION), hwnd).unwrap_or(ResolutionMode::Native);
    let codec = if get_combo(hwnd, ID_CODEC) == 1 { VideoCodec::Hevc } else { VideoCodec::H264 };
    let bitrate = match get_combo(hwnd, ID_BITRATE) {
        0 => BitrateMode::Auto,
        idx if idx >= 1 && idx <= BITRATE_CHOICES.len() as i32 => BitrateMode::FixedMbps(BITRATE_CHOICES[(idx - 1) as usize]),
        _ => BitrateMode::FixedMbps(get_text(hwnd, ID_CUSTOM_BITRATE).parse::<u32>().unwrap_or(20).clamp(1, 200)),
    };
    format_volume_hint(bitrate, resolution, fps, codec)
}

unsafe fn key_conflict_text(draft: &DraftState, current: &Settings) -> String {
    let start = KeyCombo::new(draft.start_mods | recframe_core::settings::MOD_NOREPEAT, draft.start_key);
    let pause = KeyCombo::new(draft.pause_mods | recframe_core::settings::MOD_NOREPEAT, draft.pause_key);
    if start == pause {
        return format!("冲突：开始/结束与暂停/继续不能同为 {}", start.describe());
    }
    if draft.start_mods == 0 && draft.start_key < 0x70 || draft.pause_mods == 0 && draft.pause_key < 0x70 {
        return "提示：无修饰键的普通按键容易与打字冲突，建议加 Ctrl / Alt / Shift / Win".to_string();
    }
    // 现用组合仍在注册状态，跳过探测，避免误报“被占用”。
    let is_current = |combo: KeyCombo| combo == current.start_stop || combo == current.pause_resume;
    for combo in [start, pause] {
        if is_current(combo) {
            continue;
        }
        let ok = RegisterHotKey(None, HOTKEY_PROBE_ID, HOT_KEY_MODIFIERS(combo.modifiers), combo.key).is_ok();
        if ok {
            let _ = UnregisterHotKey(None, HOTKEY_PROBE_ID);
        } else {
            return format!("冲突：{} 已被系统或其他程序占用", combo.describe());
        }
    }
    String::new()
}

unsafe fn refresh_hints_without_paint(hwnd: HWND) {
    let hint = current_output_hint(hwnd);
    if let Ok(mut guard) = UI.lock() {
        if let Some(st) = guard.as_mut() {
            st.draft.bitrate_hint = hint;
            let current = st.current.clone();
            let draft = st.draft.clone();
            st.draft.key_hint = key_conflict_text(&draft, &current);
        }
    }
    let _ = hwnd;
}

unsafe fn refresh_hints(hwnd: HWND) {
    let hint = current_output_hint(hwnd);
    if let Ok(mut guard) = UI.lock() {
        if let Some(st) = guard.as_mut() {
            st.draft.bitrate_hint = hint;
            let current = st.current.clone();
            let draft = st.draft.clone();
            st.draft.key_hint = key_conflict_text(&draft, &current);
        }
    }
    let _ = InvalidateRect(Some(hwnd), None, false);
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
    canvas.surface.fill_rect(SIDEBAR_W as f32 * s + 1.0, (h - si(56)) as f32, (w - si(SIDEBAR_W)) as f32, 1.0, ui::DIVIDER, 1.0);

    // 左上角品牌由 ID_BRAND 自绘按钮负责，这里不再重复绘制。
    match page {
        0 => {
            draw_card(canvas, 192.0 * s, 64.0 * s, 472.0 * s, 104.0 * s, s);
            draw_edit_frame(canvas, 210.0 * s, 114.0 * s, 344.0 * s, 32.0 * s, focus_edit == Some(ID_DIR_EDIT), true, s);
            draw_card(canvas, 192.0 * s, 184.0 * s, 472.0 * s, 316.0 * s, s);
            canvas.surface.fill_rect(210.0 * s, 236.0 * s, 436.0 * s, 1.0, ui::DIVIDER, 1.0);
            canvas.surface.fill_rect(210.0 * s, 288.0 * s, 436.0 * s, 1.0, ui::DIVIDER, 1.0);
            canvas.surface.fill_rect(210.0 * s, 340.0 * s, 436.0 * s, 1.0, ui::DIVIDER, 1.0);
            canvas.surface.fill_rect(210.0 * s, 392.0 * s, 436.0 * s, 1.0, ui::DIVIDER, 1.0);
            canvas.surface.fill_rect(210.0 * s, 444.0 * s, 436.0 * s, 1.0, ui::DIVIDER, 1.0);
        }
        1 => {
            draw_card(canvas, 192.0 * s, 64.0 * s, 472.0 * s, 124.0 * s, s);
            draw_card(canvas, 192.0 * s, 204.0 * s, 472.0 * s, 184.0 * s, s);
            canvas.surface.fill_rect(210.0 * s, 330.0 * s, 436.0 * s, 1.0, ui::DIVIDER, 1.0);
        }
        2 => {
            draw_card(canvas, 192.0 * s, 64.0 * s, 472.0 * s, 206.0 * s, s);
            draw_edit_frame(canvas, 292.0 * s, 134.0 * s, 70.0 * s, 28.0 * s, focus_edit == Some(ID_CUSTOM_W), custom_res_enabled, s);
            draw_edit_frame(canvas, 388.0 * s, 134.0 * s, 70.0 * s, 28.0 * s, focus_edit == Some(ID_CUSTOM_H), custom_res_enabled, s);
            draw_edit_frame(canvas, 458.0 * s, 206.0 * s, 66.0 * s, 28.0 * s, focus_edit == Some(ID_CUSTOM_BITRATE), custom_br_enabled, s);

            draw_card(canvas, 192.0 * s, 278.0 * s, 472.0 * s, 132.0 * s, s);
            canvas.surface.fill_rect(210.0 * s, 314.0 * s, 436.0 * s, 1.0, ui::DIVIDER, 1.0);
            canvas.surface.fill_rect(210.0 * s, 356.0 * s, 436.0 * s, 1.0, ui::DIVIDER, 1.0);
        }
        _ => {
            draw_card(canvas, 192.0 * s, 64.0 * s, 472.0 * s, 128.0 * s, s);
            draw_card(canvas, 192.0 * s, 208.0 * s, 472.0 * s, 292.0 * s, s);
            canvas.surface.fill_rect(210.0 * s, 256.0 * s, 436.0 * s, 1.0, ui::DIVIDER, 1.0);
            canvas.surface.fill_rect(210.0 * s, 304.0 * s, 436.0 * s, 1.0, ui::DIVIDER, 1.0);
            canvas.surface.fill_rect(210.0 * s, 352.0 * s, 436.0 * s, 1.0, ui::DIVIDER, 1.0);
            canvas.surface.fill_rect(210.0 * s, 400.0 * s, 436.0 * s, 1.0, ui::DIVIDER, 1.0);
            canvas.surface.fill_rect(210.0 * s, 448.0 * s, 436.0 * s, 1.0, ui::DIVIDER, 1.0);
            draw_overlay_preview_scene(canvas, draft, res, s);
        }
    }

    if page != 3 {
        canvas.flush_pixels();
    }


    let title = match page {
        0 => "常规",
        1 => "快捷键与目标",
        2 => "画面与声音",
        _ => "取景与提示",
    };
    canvas.draw_text(
        res.font_page_title,
        title,
        RECT { left: si(192), top: si(20), right: si(664), bottom: si(48) },
        ui::INK,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    match page {
        0 => {
            canvas.draw_text(
                res.font_card_title,
                "保存目录",
                RECT { left: si(210), top: si(78), right: si(644), bottom: si(102) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "开机自动启动",
                RECT { left: si(210), top: si(194), right: si(580), bottom: si(226) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "录制后自动释放闲置内存",
                RECT { left: si(210), top: si(246), right: si(580), bottom: si(278) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "录制后自动清理临时缓存",
                RECT { left: si(210), top: si(298), right: si(500), bottom: si(330) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "录完把视频复制到剪贴板",
                RECT { left: si(210), top: si(350), right: si(580), bottom: si(382) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "保存后弹出 Windows 通知",
                RECT { left: si(210), top: si(402), right: si(580), bottom: si(434) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "自动安装普通更新",
                RECT { left: si(210), top: si(454), right: si(480), bottom: si(486) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }
        1 => {
            canvas.draw_text(
                res.font_card_title,
                "全局快捷键",
                RECT { left: si(210), top: si(74), right: si(644), bottom: si(96) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "开始 / 结束",
                RECT { left: si(210), top: si(102), right: si(288), bottom: si(130) },
                ui::INK_MUTED,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "暂停 / 继续",
                RECT { left: si(210), top: si(140), right: si(288), bottom: si(168) },
                ui::INK_MUTED,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_card_title,
                "录制目标",
                RECT { left: si(210), top: si(214), right: si(644), bottom: si(236) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                &draft.last_target_text,
                RECT { left: si(210), top: si(338), right: si(472), bottom: si(366) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
            canvas.draw_text(
                res.font_body,
                "倒计时",
                RECT { left: si(486), top: si(338), right: si(540), bottom: si(366) },
                ui::INK_MUTED,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "停止键长按确认",
                RECT { left: si(210), top: si(398), right: si(524), bottom: si(426) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                &draft.key_hint,
                RECT { left: si(210), top: si(434), right: si(644), bottom: si(456) },
                if draft.key_hint.starts_with("冲突") { (190u8, 35u8, 43u8) } else { ui::INK_SUB },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }
        2 => {
            canvas.draw_text(
                res.font_card_title,
                "视频",
                RECT { left: si(210), top: si(72), right: si(644), bottom: si(92) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "帧率",
                RECT { left: si(210), top: si(98), right: si(250), bottom: si(126) },
                ui::INK_MUTED,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "分辨率",
                RECT { left: si(430), top: si(98), right: si(478), bottom: si(126) },
                ui::INK_MUTED,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "自定义上限",
                RECT { left: si(210), top: si(134), right: si(288), bottom: si(162) },
                if custom_res_enabled { ui::INK_MUTED } else { ui::INK_DISABLED },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "×",
                RECT { left: si(368), top: si(134), right: si(384), bottom: si(162) },
                if custom_res_enabled { ui::INK_MUTED } else { ui::INK_DISABLED },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "视频编码",
                RECT { left: si(210), top: si(170), right: si(288), bottom: si(198) },
                ui::INK_MUTED,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "录制鼠标光标",
                RECT { left: si(496), top: si(170), right: si(590), bottom: si(198) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "视频码率",
                RECT { left: si(210), top: si(206), right: si(288), bottom: si(234) },
                ui::INK_MUTED,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                "Mbps",
                RECT { left: si(532), top: si(206), right: si(644), bottom: si(234) },
                if custom_br_enabled { ui::INK_MUTED } else { ui::INK_DISABLED },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                &draft.bitrate_hint,
                RECT { left: si(210), top: si(240), right: si(644), bottom: si(260) },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );

            canvas.draw_text(
                res.font_body,
                "录制系统声音",
                RECT { left: si(210), top: si(280), right: si(580), bottom: si(308) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "录制麦克风",
                RECT { left: si(210), top: si(322), right: si(580), bottom: si(350) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "麦克风设备",
                RECT { left: si(210), top: si(364), right: si(288), bottom: si(392) },
                if draft.record_microphone { ui::INK_MUTED } else { ui::INK_DISABLED },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }
        _ => {
            canvas.draw_text(
                res.font_body,
                "显示取景红框与时间码",
                RECT { left: si(210), top: si(218), right: si(580), bottom: si(246) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            let sub_color = if draft.show_border { ui::INK } else { ui::INK_DISABLED };
            canvas.draw_text(
                res.font_body,
                "将取景边框录入成片",
                RECT { left: si(210), top: si(266), right: si(580), bottom: si(294) },
                sub_color,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "将时间码录入成片",
                RECT { left: si(210), top: si(314), right: si(580), bottom: si(342) },
                sub_color,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "播放录制提示音",
                RECT { left: si(210), top: si(362), right: si(516), bottom: si(390) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "取景红框粗细",
                RECT { left: si(210), top: si(416), right: si(500), bottom: si(444) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_body,
                "提示音风格",
                RECT { left: si(210), top: si(464), right: si(450), bottom: si(492) },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }
    }
}

unsafe fn draw_combo_control(dis: &DRAWITEMSTRUCT, st: &UiState) {
    let item_id = dis.itemID;
    let is_field = item_id == u32::MAX;
    let w = (dis.rcItem.right - dis.rcItem.left).max(1);
    let h = (dis.rcItem.bottom - dis.rcItem.top).max(1);
    let Some(mut canvas) = DibCanvas::new(w, h) else { return };
    let disabled = (dis.itemState.0 & ODS_DISABLED.0) != 0;
    if is_field {
        let index = (SendMessageW(
            dis.hwndItem,
            CB_GETCURSEL,
            Some(WPARAM(0)),
            Some(LPARAM(0)),
        ).0 as i32).max(0);
        canvas.surface.fill(if disabled { ui::INPUT_DISABLED } else { ui::INPUT });
        let text = combo_item_text(dis.hwndItem, index);
        canvas.surface.fill_round_rect(0.5, 0.5, w as f32 - 1.0, h as f32 - 1.0, 8.0 * st.scale, if disabled { ui::INPUT_DISABLED } else { ui::INPUT }, 1.0);
        canvas.surface.stroke_round_rect(0.5, 0.5, w as f32 - 1.0, h as f32 - 1.0, 8.0 * st.scale, 1.0, ui::BORDER_STRONG, 1.0);
        let fg = if disabled { ui::INK_DISABLED } else { ui::INK };
        let ax = w as f32 - (13.0 * st.scale);
        let ay = h as f32 * 0.5;
        canvas.surface.stroke_segment(ax - 3.6, ay - 1.6, ax, ay + 2.0, 1.5, fg, 0.85);
        canvas.surface.stroke_segment(ax, ay + 2.0, ax + 3.6, ay - 1.6, 1.5, fg, 0.85);
        canvas.flush_pixels();
        canvas.draw_text(
            st.res.font_body,
            &text,
            RECT { left: 10, top: 0, right: w - 22, bottom: h },
            fg,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    } else {
        let selected = (dis.itemState.0 & ODS_SELECTED.0) != 0;
        canvas.surface.fill(if selected { ui::SELECTED_BG } else { ui::INPUT });
        let text = combo_item_text(dis.hwndItem, item_id as i32);
        canvas.flush_pixels();
        canvas.draw_text(
            st.res.font_body,
            &text,
            RECT { left: 8, top: 0, right: w - 8, bottom: h },
            if selected { ui::ACCENT_DEEP } else { ui::INK },
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }
    canvas.blit_to(dis.hDC, dis.rcItem.left, dis.rcItem.top);
}

unsafe fn combo_item_text(combo: HWND, index: i32) -> String {
    if index < 0 {
        return String::new();
    }
    let len = SendMessageW(combo, CB_GETLBTEXTLEN, Some(WPARAM(index as usize)), Some(LPARAM(0))).0 as i32;
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize + 1];
    let copied = SendMessageW(
        combo,
        CB_GETLBTEXT,
        Some(WPARAM(index as usize)),
        Some(LPARAM(buf.as_mut_ptr() as isize)),
    ).0 as usize;
    String::from_utf16_lossy(&buf[..copied.min(buf.len())])
}

fn draw_owner_control(dis: &DRAWITEMSTRUCT, st: &UiState) {
    let id = dis.CtlID as i32;
    let hovered = st.hovered == Some(dis.hwndItem);
    let pressed = (dis.itemState.0 & ODS_SELECTED.0) != 0;
    let disabled = (dis.itemState.0 & ODS_DISABLED.0) != 0;
    let focused = (dis.itemState.0 & ODS_FOCUS.0) != 0;

    match id {
        ID_BRAND => {
            // 品牌区：与网站一致的红色圆角方块 + 相机取景环白点，点击打开官网。
            let w = dis.rcItem.right - dis.rcItem.left;
            let h = dis.rcItem.bottom - dis.rcItem.top;
            let scale = st.scale.max(1.0);
            if let Some(mut canvas) = DibCanvas::new(w, h) {
                canvas.surface.fill(ui::SIDEBAR);
                let ic = (26.0 * scale).round() as i32;
                let brand = ui::render_brand_pixels(ic, ui::BRAND_IDLE, false);
                // 按钮从 (8,8) 开始，图标左边放在 14 逻辑像素处，绝对位置 22，与导航图标列对齐。
                let ix = (14.0 * scale).round() as i32;
                let iy = ((h - ic) / 2).max(0);
                for py in 0..ic {
                    for px in 0..ic {
                        let p = brand.pixels[(py * ic + px) as usize];
                        let a = ((p >> 24) & 0xFF) as f32 / 255.0;
                        if a > 0.002 {
                            let c = (((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8);
                            canvas.surface.blend_opaque(ix + px, iy + py, c, a);
                        }
                    }
                }
                canvas.flush_pixels();
                let text_left = ix + ic + (8.0 * scale).round() as i32;
                let top15 = (5.0 * scale).round() as i32;
                let bottom31 = (30.0 * scale).round() as i32;
                canvas.draw_text(
                    st.res.font_brand,
                    "RECFrame",
                    RECT { left: text_left, top: top15, right: w - 2, bottom: bottom31 },
                    ui::INK,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );
                canvas.draw_text(
                    st.res.font_sub,
                    &format!("v{}", env!("CARGO_PKG_VERSION")),
                    RECT { left: text_left + 1, top: bottom31 - (2.0 * scale) as i32, right: w - 2, bottom: h - (2.0 * scale) as i32 },
                    ui::INK_SUB,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );
                canvas.blit_to(dis.hDC, dis.rcItem.left, dis.rcItem.top);
            }
        }
        ID_BORDER_WIDTH | ID_SOUND_STYLE => {
            let label = if id == ID_BORDER_WIDTH {
                match st.draft.border_width {
                    recframe_core::settings::BorderWidth::Thin => "细（2 像素）",
                    recframe_core::settings::BorderWidth::Normal => "标准（3.5 像素）",
                    recframe_core::settings::BorderWidth::Thick => "粗（6 像素）",
                }
            } else {
                match st.draft.sound_style {
                    recframe_core::settings::SoundStyle::Soft => "柔和（默认）",
                    recframe_core::settings::SoundStyle::Chime => "双音提示",
                    recframe_core::settings::SoundStyle::System => "系统提示音",
                }
            };
            ui::draw_button(
                dis.hDC,
                dis.rcItem,
                &format!("{label}  ›"),
                st.res.font_body,
                ButtonStyle::Secondary,
                hovered,
                pressed,
                disabled,
                focused,
                ui::CARD,
                st.scale,
            );
        }
        ID_HOLD_STOP => {
            let ms = st.draft.hold_stop_ms;
            let on = ms > 0;
            let label = match ms {
                500 => "长按 0.5 秒",
                800 => "长按 0.8 秒",
                1200 => "长按 1.2 秒",
                _ => "按一下",
            };
            ui::draw_button(
                dis.hDC,
                dis.rcItem,
                label,
                st.res.font_btn,
                ButtonStyle::PillToggle { active: on },
                hovered,
                pressed,
                disabled,
                focused,
                ui::CANVAS,
                st.scale,
            );
        }
        ID_KEY_START | ID_KEY_PAUSE => {
            let (mods, key, capturing) = if id == ID_KEY_START {
                (st.draft.start_mods, st.draft.start_key, st.capture_slot == Some(ID_CAPTURE_START))
            } else {
                (st.draft.pause_mods, st.draft.pause_key, st.capture_slot == Some(ID_CAPTURE_PAUSE))
            };
            let combo = KeyCombo::new(mods, key);
            let label = if capturing { "按下按键…".to_string() } else { combo.describe() };
            let style = if capturing { ButtonStyle::PillToggle { active: true } } else { ButtonStyle::Secondary };
            ui::draw_button(
                dis.hDC,
                dis.rcItem,
                &label,
                st.res.font_btn,
                style,
                hovered,
                pressed,
                disabled,
                focused,
                ui::CARD,
                st.scale,
            );
        }
        ID_COUNTDOWN => {
            let on = st.draft.countdown_on;
            ui::draw_button(
                dis.hDC,
                dis.rcItem,
                if on { "倒计时" } else { "关闭" },
                st.res.font_btn,
                ButtonStyle::PillToggle { active: on },
                hovered,
                pressed,
                disabled,
                focused,
                ui::CARD,
                st.scale,
            );
        }
        ID_NAV_GENERAL | ID_NAV_HOTKEY | ID_NAV_MEDIA | ID_NAV_OVERLAY => {
            let idx = (id - ID_NAV_GENERAL) as usize;
            let (text, glyph) = match idx {
                0 => ("常规", GlyphKind::General),
                1 => ("快捷键与目标", GlyphKind::Hotkey),
                2 => ("画面与声音", GlyphKind::Media),
                _ => ("取景与提示", GlyphKind::Frame),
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
        ID_BROWSE | ID_CLEAN_CACHE_NOW | ID_CHECK_UPDATE => {
            let text = match id {
                ID_BROWSE => "浏览…",
                ID_CLEAN_CACHE_NOW => "清理缓存",
                ID_CHECK_UPDATE => "检查更新",
                _ => "",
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
        ID_IMPORT_CONFIG => {
            ui::draw_button(
                dis.hDC,
                dis.rcItem,
                "导入配置",
                st.res.font_btn,
                ButtonStyle::Secondary,
                hovered,
                pressed,
                disabled,
                focused,
                ui::CANVAS,
                st.scale,
            );
        }
        ID_CLOSE_WINDOW => {
            ui::draw_button(
                dis.hDC,
                dis.rcItem,
                "×",
                st.res.font_btn,
                ButtonStyle::Ghost,
                hovered,
                pressed,
                disabled,
                focused,
                ui::CANVAS,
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
                ID_TARGET_MOUSE => (TargetMode::Mouse, GlyphKind::Monitor, "全屏录制", "自动录光标所在屏幕"),
                ID_TARGET_ASK => (TargetMode::Ask, GlyphKind::TargetAsk, "选择窗口或区域", "自动列出窗口或框选"),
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
        | ID_SOUND_EFFECTS
        | ID_COPY_PATH
        | ID_NOTIFY_SAVED
        | ID_AUTO_UPDATE => {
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
                ID_COPY_PATH => st.draft.copy_path,
                ID_NOTIFY_SAVED => st.draft.notify_saved,
                ID_AUTO_UPDATE => st.draft.auto_update,
                _ => st.draft.sound_effects,
            };
            let progress = st.toggle_anim.get(&id).map(|(v, _)| *v).unwrap_or(if checked { 1.0 } else { 0.0 });
            ui::draw_toggle(dis.hDC, dis.rcItem, checked, hovered, disabled, focused, ui::CARD, st.scale, progress);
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
            ID_COPY_PATH => st.draft.copy_path = !st.draft.copy_path,
            ID_NOTIFY_SAVED => st.draft.notify_saved = !st.draft.notify_saved,
            ID_AUTO_UPDATE => st.draft.auto_update = !st.draft.auto_update,
            _ => return,
        }
        st.page
    };
    let target = {
        let g = UI.lock().ok();
        let on = g.as_ref().and_then(|g| g.as_ref().map(|st| match id {
            ID_AUTOSTART => st.draft.autostart,
            ID_TRIM => st.draft.trim_memory,
            ID_AUTO_CLEAN => st.draft.auto_clean_cache,
            ID_RECORD_CURSOR => st.draft.record_cursor,
            ID_SOUND_SYSTEM => st.draft.record_system_audio,
            ID_MIC => st.draft.record_microphone,
            ID_SHOW_BORDER => st.draft.show_border,
            ID_RECORD_BORDER => st.draft.record_border,
            ID_RECORD_BAR => st.draft.record_control_bar,
            ID_COPY_PATH => st.draft.copy_path,
            ID_NOTIFY_SAVED => st.draft.notify_saved,
            ID_AUTO_UPDATE => st.draft.auto_update,
            _ => st.draft.sound_effects,
        }));
        on.unwrap_or(false)
    };
    if let Ok(mut g) = UI.lock() {
        if let Some(st) = g.as_mut() {
            let cur = st.toggle_anim.get(&id).map(|(v, _)| *v).unwrap_or(if target { 0.0 } else { 1.0 });
            st.toggle_anim.insert(id, (cur, if target { 1.0 } else { 0.0 }));
        }
    }
    if let Ok(ctrl) = GetDlgItem(Some(hwnd), id) {
        let _ = InvalidateRect(Some(ctrl), None, false);
    }
    let _ = SetTimer(Some(hwnd), TIMER_ANIM, ANIM_FRAME_MS, None);
    sync_enabled(hwnd);
    // 第 3 页左侧有红框预览，开关一翻就要重画预览；其他页只重画被点的开关本身。
    if page == 3 {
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

    let start_stop = KeyCombo::new(draft.start_mods | recframe_core::settings::MOD_NOREPEAT, draft.start_key);
    let pause_resume = KeyCombo::new(draft.pause_mods | recframe_core::settings::MOD_NOREPEAT, draft.pause_key);
    if start_stop == pause_resume {
        return Err(format!(
            "开始/结束和暂停/继续不能是同一个组合（{}）。",
            start_stop.describe()
        ));
    }
    if start_stop.key == 0 || pause_resume.key == 0 {
        return Err("快捷键还没按下：请点击按钮后按一个键。".to_string());
    }

    let countdown_seconds = if draft.countdown_on {
        let text = get_text(hwnd, ID_COUNTDOWN_EDIT);
        let secs = text
            .parse::<u32>()
            .map_err(|_| "倒计时要填 1 到 60 之间的整数秒。".to_string())?;
        if !(1..=60).contains(&secs) {
            return Err("倒计时要在 1 到 60 秒之间。".to_string());
        }
        secs
    } else {
        0
    };
    let fps_idx = get_combo(hwnd, ID_FPS);
    let fps = if fps_idx >= 0 && (fps_idx as usize) < FPS_CHOICES.len() {
        FpsMode::Fixed(FPS_CHOICES[fps_idx as usize])
    } else {
        FpsMode::FollowRefresh
    };
    let resolution = match get_combo(hwnd, ID_RESOLUTION) {
        idx if idx >= 1 && (idx as usize) <= RESOLUTION_CHOICES.len() => {
            ResolutionMode::Height(RESOLUTION_CHOICES[(idx - 1) as usize])
        }
        idx if idx == RESOLUTION_CHOICES.len() as i32 + 1 => {
            let w = get_text(hwnd, ID_CUSTOM_W).parse::<u32>().map_err(|_| "自定义宽度要填 320 到 16384 的整数。".to_string())?;
            let h = get_text(hwnd, ID_CUSTOM_H).parse::<u32>().map_err(|_| "自定义高度要填 240 到 16384 的整数。".to_string())?;
            if !(320..=16384).contains(&w) || !(240..=16384).contains(&h) {
                return Err("自定义宽高要在 320×240 到 16384×16384 之间。".to_string());
            }
            ResolutionMode::Custom { max_width: w, max_height: h }
        }
        _ => ResolutionMode::Native,
    };
    let codec = if get_combo(hwnd, ID_CODEC) == 1 {
        VideoCodec::Hevc
    } else {
        VideoCodec::H264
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
        codec,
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
        copy_path: draft.copy_path,
        notify_saved: draft.notify_saved,
        auto_update: draft.auto_update,
        hold_stop_ms: draft.hold_stop_ms,
        border_width: draft.border_width,
        sound_style: draft.sound_style,
        camera_enabled: current.camera_enabled,
        camera_device: current.camera_device.clone(),
        camera_corner: current.camera_corner,
        camera_scale: current.camera_scale,
        camera_mirror: current.camera_mirror,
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
    if settings.output_dir != current.output_dir {
        let msg = format!("保存目录改为\n{}？", settings.output_dir.display());
        let text = wide(&msg);
        let caption = wide("更改保存目录");
        let answer = MessageBoxW(
            Some(hwnd),
            PCWSTR(text.as_ptr()),
            PCWSTR(caption.as_ptr()),
            windows::Win32::UI::WindowsAndMessaging::MB_YESNO
                | windows::Win32::UI::WindowsAndMessaging::MB_ICONQUESTION,
        );
        if answer != windows::Win32::UI::WindowsAndMessaging::IDYES {
            log::info("用户取消更改保存目录，设置未保存");
            return;
        }
    }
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

unsafe fn import_config(hwnd: HWND) {
    let result: windows::core::Result<IFileOpenDialog> =
        CoCreateInstance(&FileOpenDialog, None::<&windows::core::IUnknown>, CLSCTX_ALL);
    let Ok(dialog) = result else { return };
    if let Ok(options) = dialog.GetOptions() {
        let _ = dialog.SetOptions(options | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST);
    }
    let filter_name = wide("RECFrame 配置 (*.ini)");
    let filter_spec = wide("*.ini");
    let filters = [COMDLG_FILTERSPEC {
        pszName: PCWSTR(filter_name.as_ptr()),
        pszSpec: PCWSTR(filter_spec.as_ptr()),
    }];
    let _ = dialog.SetFileTypes(&filters);
    if dialog.Show(Some(hwnd)).is_err() {
        return;
    }
    let Ok(item) = dialog.GetResult() else { return };
    let item: IShellItem = item;
    let Ok(name) = item.GetDisplayName(SIGDN_FILESYSPATH) else { return };
    if name.0.is_null() {
        return;
    }
    let path = name.to_string().unwrap_or_default();
    CoTaskMemFree(Some(name.0 as *const c_void));
    if path.is_empty() {
        return;
    }
    let path = std::path::PathBuf::from(path);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let looks_valid = text.lines().any(|line| {
        let key = line.split('=').next().unwrap_or("").trim();
        matches!(key, "output_dir" | "fps" | "resolution" | "codec" | "copy_video" | "copy_path")
    });
    if !looks_valid {
        show_info(hwnd, "导入配置", "这个文件不是 RECFrame 的 ini 配置，没有改动当前设置。");
        return;
    }
    let imported = Settings::load_from(&path);
    if let Ok(mut guard) = UI.lock() {
        if let Some(st) = guard.as_mut() {
            st.draft = DraftState::from_settings(&imported);
        }
    }
    populate(hwnd, &imported);
    sync_enabled(hwnd);
    refresh_hints(hwnd);
    let _ = InvalidateRect(Some(hwnd), None, false);
    let _ = UpdateWindow(hwnd);
    show_info(hwnd, "导入配置", "配置已读入，点「保存」后生效。");
}

unsafe fn close(hwnd: HWND) {
    let _ = DestroyWindow(hwnd);
}

/// 有未保存改动时询问：是=保存并关闭，否=不保存关闭，取消=留下继续改。
unsafe fn confirm_close(hwnd: HWND) {
    let Some(current) = UI.lock().ok().and_then(|guard| guard.as_ref().map(|state| state.current.clone())) else {
        close(hwnd);
        return;
    };
    let dirty = match collect(hwnd, &current) {
        Ok(settings) => settings.serialize() != current.serialize(),
        Err(_) => true,
    };
    if !dirty {
        close(hwnd);
        return;
    }
    let msg = "保存更改？";
    let text = wide(msg);
    let caption = wide("未保存");
    let answer = MessageBoxW(
        Some(hwnd),
        PCWSTR(text.as_ptr()),
        PCWSTR(caption.as_ptr()),
        windows::Win32::UI::WindowsAndMessaging::MB_YESNOCANCEL
            | windows::Win32::UI::WindowsAndMessaging::MB_ICONWARNING,
    );
    if answer == windows::Win32::UI::WindowsAndMessaging::IDYES {
        save(hwnd);
    } else if answer == windows::Win32::UI::WindowsAndMessaging::IDNO {
        close(hwnd);
    }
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
            let custom_res = get_combo(hwnd, ID_RESOLUTION) == (RESOLUTION_CHOICES.len() as i32 + 1);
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
        0x0308 => { // WM_CTLCOLORLISTBOX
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
                    if dis.CtlType == ODT_COMBOBOX {
                        draw_combo_control(dis, st);
                    } else {
                        draw_owner_control(dis, st);
                    }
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
                    let x_in = lx >= (210.0 * s) as i32 && lx <= (644.0 * s) as i32;
                    if !x_in {
                        return None;
                    }
                    let y = (ly as f32 / s).round() as i32;
                    match st.page {
                        0 if (188..=234).contains(&y) => Some(ID_AUTOSTART),
                        0 if (238..=286).contains(&y) => Some(ID_TRIM),
                        0 if (290..=338).contains(&y) && lx <= (500.0 * s) as i32 => Some(ID_AUTO_CLEAN),
                        0 if (340..=392).contains(&y) => Some(ID_COPY_PATH),
                        0 if (392..=444).contains(&y) => Some(ID_NOTIFY_SAVED),
                        0 if (444..=498).contains(&y) && lx <= (480.0 * s) as i32 => Some(ID_AUTO_UPDATE),
                        2 if (168..=198).contains(&y) && lx >= (494.0 * s) as i32 => Some(ID_RECORD_CURSOR),
                        2 if (272..=312).contains(&y) => Some(ID_SOUND_SYSTEM),
                        2 if (316..=354).contains(&y) => Some(ID_MIC),
                        3 if (210..=254).contains(&y) => Some(ID_SHOW_BORDER),
                        3 if (258..=302).contains(&y) => Some(ID_RECORD_BORDER),
                        3 if (306..=350).contains(&y) => Some(ID_RECORD_BAR),
                        3 if (354..=398).contains(&y) && lx <= (516.0 * s) as i32 => Some(ID_SOUND_EFFECTS),
                        _ => None,
                    }
                })
            });
            if let Some(id) = hit {
                toggle_draft_control(hwnd, id);
                return LRESULT(0);
            }
        }
        WM_NCHITTEST => {
            let x = (lparam.0 & 0xFFFF) as u16 as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
            let mut pt = POINT { x, y };
            let _ = ScreenToClient(hwnd, &mut pt);
            let scale = ui::dpi_for_window(hwnd) as f32 / 96.0;
            if pt.y >= 0 && pt.y < (46.0 * scale) as i32 {
                return LRESULT(HTCAPTION as isize);
            }
            return LRESULT(HTCLIENT as isize);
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
                    confirm_close(hwnd);
                    return LRESULT(0);
                }
                ID_CLOSE_WINDOW => {
                    confirm_close(hwnd);
                    return LRESULT(0);
                }
                ID_IMPORT_CONFIG => {
                    import_config(hwnd);
                    return LRESULT(0);
                }
                ID_BRAND => {
                    let url = wide(SITE_URL);
                    let result = ShellExecuteW(
                        Some(hwnd),
                        windows::core::w!("open"),
                        PCWSTR(url.as_ptr()),
                        PCWSTR::null(),
                        PCWSTR::null(),
                        windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                    );
                    if (result.0 as isize) <= 32 {
                        log::error("打开官网失败");
                    }
                    return LRESULT(0);
                }
                ID_KEY_START => {
                    begin_capture(hwnd, ID_CAPTURE_START);
                    return LRESULT(0);
                }
                ID_KEY_PAUSE => {
                    begin_capture(hwnd, ID_CAPTURE_PAUSE);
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
                ID_CHECK_UPDATE => {
                    crate::tray::manual_update_check();
                    show_info(hwnd, "检查更新", "已在后台联网检查，有新版本会弹窗提示或自动安装。");
                    return LRESULT(0);
                }
                ID_HOLD_STOP => {
                    if let Ok(mut g) = UI.lock() {
                        if let Some(st) = g.as_mut() {
                            let choices = recframe_core::settings::HOLD_STOP_CHOICES;
                            let idx = choices.iter().position(|&v| v == st.draft.hold_stop_ms).unwrap_or(0);
                            st.draft.hold_stop_ms = choices[(idx + 1) % choices.len()];
                        }
                    }
                    if let Ok(c) = GetDlgItem(Some(hwnd), ID_HOLD_STOP) {
                        let _ = InvalidateRect(Some(c), None, false);
                    }
                    return LRESULT(0);
                }
                ID_BORDER_WIDTH => {
                    if let Ok(mut g) = UI.lock() {
                        if let Some(st) = g.as_mut() {
                            st.draft.border_width = match st.draft.border_width {
                                recframe_core::settings::BorderWidth::Normal => recframe_core::settings::BorderWidth::Thick,
                                recframe_core::settings::BorderWidth::Thick => recframe_core::settings::BorderWidth::Thin,
                                recframe_core::settings::BorderWidth::Thin => recframe_core::settings::BorderWidth::Normal,
                            };
                        }
                    }
                    if let Ok(c) = GetDlgItem(Some(hwnd), ID_BORDER_WIDTH) {
                        let _ = InvalidateRect(Some(c), None, false);
                    }
                    if let Ok(c) = GetDlgItem(Some(hwnd), ID_BORDER_WIDTH) {
                        let _ = UpdateWindow(c);
                    }
                    return LRESULT(0);
                }
                ID_SOUND_STYLE => {
                    let style = if let Ok(mut g) = UI.lock() {
                        if let Some(st) = g.as_mut() {
                            st.draft.sound_style = match st.draft.sound_style {
                                recframe_core::settings::SoundStyle::Soft => recframe_core::settings::SoundStyle::Chime,
                                recframe_core::settings::SoundStyle::Chime => recframe_core::settings::SoundStyle::System,
                                recframe_core::settings::SoundStyle::System => recframe_core::settings::SoundStyle::Soft,
                            };
                            st.draft.sound_style
                        } else {
                            recframe_core::settings::SoundStyle::Soft
                        }
                    } else {
                        recframe_core::settings::SoundStyle::Soft
                    };
                    if let Ok(c) = GetDlgItem(Some(hwnd), ID_SOUND_STYLE) {
                        let _ = InvalidateRect(Some(c), None, false);
                        let _ = UpdateWindow(c);
                    }
                    // 选中提示音风格后立刻试听，不再单独放“试听”按钮。
                    sound::play_async_style(Cue::Start, style);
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
                    refresh_hints(hwnd);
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
                    refresh_hints(hwnd);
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
                | ID_SOUND_EFFECTS
                | ID_COPY_PATH
                | ID_NOTIFY_SAVED
                | ID_AUTO_UPDATE => {
                    toggle_draft_control(hwnd, id);
                    return LRESULT(0);
                }
                ID_RESOLUTION | ID_BITRATE | ID_FPS | ID_CODEC if code == CBN_SELCHANGE => {
                    sync_enabled(hwnd);
                    refresh_hints(hwnd);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return LRESULT(0);
                }
                ID_COUNTDOWN => {
                    if let Ok(mut g) = UI.lock() {
                        if let Some(st) = g.as_mut() {
                            st.draft.countdown_on = !st.draft.countdown_on;
                        }
                    }
                    sync_enabled(hwnd);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return LRESULT(0);
                }
                ID_CUSTOM_W | ID_CUSTOM_H | ID_CUSTOM_BITRATE | ID_COUNTDOWN_EDIT if code == EN_CHANGE => {
                    refresh_hints(hwnd);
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
        WM_TIMER if wparam.0 == TIMER_ANIM => {
            run_animation_frame(hwnd);
            return LRESULT(0);
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let capturing = UI.lock().ok().and_then(|g| g.as_ref().and_then(|s| s.capture_slot)).is_some();
            if capturing {
                handle_capture_key(hwnd, message, wparam, lparam);
                return LRESULT(0);
            }
        }
        WM_CLOSE => {
            confirm_close(hwnd);
            return LRESULT(0);
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), TIMER_ANIM);
            if let Ok(mut guard) = UI.lock() {
                let _ = guard.take();
            }
            // 设置窗口关闭后把绘制位图和控件占用的工作集还给系统，空闲时只留托盘本身。
            match crate::diagnostics::trim_own_working_set() {
                Ok((before, after)) => log::info(format!("设置窗口关闭，回收内存：工作集 {before:.1} MB → {after:.1} MB")),
                Err(err) => log::warn(format!("设置窗口关闭后回收内存失败：{err}")),
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, message, wparam, lparam)
}

pub fn dispatch_dialog_message(hwnd: HWND, message: &MSG) -> bool {
    // 拦截按键捕获态：无论焦点在哪个子控件，都先把这一下按键交给快捷键录制。
    unsafe {
        if message.message == windows::Win32::UI::WindowsAndMessaging::WM_KEYDOWN
            || message.message == windows::Win32::UI::WindowsAndMessaging::WM_SYSKEYDOWN
        {
            let capturing = UI.lock().ok().and_then(|g| g.as_ref().and_then(|s| s.capture_slot)).is_some();
            if capturing {
                handle_capture_key(hwnd, message.message, message.wParam, message.lParam);
                return true;
            }
        }
        // 捕获态下也吞掉后续字符消息，避免发出“叮”声或写进输入框。
        if UI.lock().ok().and_then(|g| g.as_ref().and_then(|s| s.capture_slot)).is_some()
            && (message.message == windows::Win32::UI::WindowsAndMessaging::WM_CHAR
                || message.message == windows::Win32::UI::WindowsAndMessaging::WM_SYSCHAR)
        {
            return true;
        }
        IsDialogMessageW(hwnd, message).as_bool()
    }
}

unsafe fn begin_capture(hwnd: HWND, slot: i32) {
    if let Ok(mut g) = UI.lock() {
        if let Some(st) = g.as_mut() {
            st.capture_slot = Some(slot);
        }
    }
    let id = if slot == ID_CAPTURE_START { ID_KEY_START } else { ID_KEY_PAUSE };
    if let Ok(c) = GetDlgItem(Some(hwnd), id) {
        let _ = InvalidateRect(Some(c), None, false);
    }
    let _ = SetTimer(Some(hwnd), TIMER_ANIM, ANIM_FRAME_MS, None);
}

fn key_from_vk(vk: u32) -> Option<u32> {
    // 只拦截纯修饰键，等待用户按下真正的按键。
    if matches!(vk as u16, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0x5D | 0xA0..=0xA5 | 0x5F) {
        return None;
    }
    Some(vk & 0xFF)
}

unsafe fn handle_capture_key(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) {
    let vk = wparam.0 as u32;
    let is_sys = msg == windows::Win32::UI::WindowsAndMessaging::WM_SYSKEYDOWN;
    let scan = ((lparam.0 >> 16) & 0xFF) as u32;
    let extended = ((lparam.0 >> 24) & 1) != 0;
    let _ = scan;
    let _ = extended;
    if vk == VK_ESCAPE.0 as u32 {
        if let Ok(mut g) = UI.lock() {
            if let Some(st) = g.as_mut() {
                st.capture_slot = None;
            }
        }
        let _ = InvalidateRect(Some(hwnd), None, false);
        return;
    }
    if is_sys && (vk == VK_RETURN.0 as u32 || vk == VK_TAB.0 as u32) {
        return;
    }
    let Some(key) = key_from_vk(vk) else { return };
    let mods = modifiers_now();
    // 拒绝没有任何修饰键的普通字母/数字/方向/空格/回车等，避免单按 A 就把快捷键设成 A。
    let is_edit_key = [
        VK_SPACE.0 as u32, VK_RETURN.0 as u32, VK_TAB.0 as u32, VK_BACK.0 as u32,
        VK_UP.0 as u32, VK_DOWN.0 as u32, VK_LEFT.0 as u32, VK_RIGHT.0 as u32,
        VK_HOME.0 as u32, VK_END.0 as u32, VK_DELETE.0 as u32, VK_INSERT.0 as u32,
    ]
    .contains(&key);
    let is_alnum = (0x30..=0x39).contains(&key) || (0x41..=0x5A).contains(&key);
    if (is_edit_key || is_alnum) && mods == 0 {
        return;
    }
    let mut accepted = false;
    if let Ok(mut g) = UI.lock() {
        if let Some(st) = g.as_mut() {
            if let Some(slot) = st.capture_slot.take() {
                if slot == ID_CAPTURE_START {
                    st.draft.start_mods = mods;
                    st.draft.start_key = key;
                } else {
                    st.draft.pause_mods = mods;
                    st.draft.pause_key = key;
                }
                accepted = true;
            }
        }
    }
    if accepted {
        refresh_hints(hwnd);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn modifiers_now() -> u32 {
    unsafe {
        let mut m = 0u32;
        let down = |vk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| -> bool {
            (GetKeyState(vk.0 as i32) as u16 & 0x8000) != 0
        };
        if down(VK_CONTROL) { m |= MOD_CONTROL; }
        if down(VK_MENU) { m |= MOD_ALT; }
        if down(VK_SHIFT) { m |= MOD_SHIFT; }
        if down(VK_LWIN) || down(VK_RWIN) { m |= MOD_WIN; }
        m
    }
}

unsafe fn run_animation_frame(hwnd: HWND) {
    let mut need_more = false;
    let mut changed: Vec<i32> = Vec::new();
    let mut preview_dirty = false;
    if let Ok(mut g) = UI.lock() {
        if let Some(st) = g.as_mut() {
            let mut any = false;
            for (id, (cur, target)) in st.toggle_anim.iter_mut() {
                let c = *cur;
                let t = *target;
                if (c - t).abs() > 0.01 {
                    *cur = c + (t - c) * 0.28;
                    changed.push(*id);
                    any = true;
                } else if (c - t).abs() > 0.0001 {
                    *cur = t;
                    changed.push(*id);
                }
            }
            need_more = any || st.capture_slot.is_some();
            preview_dirty = st.page == 3 && !changed.is_empty();
        }
    }
    // 只刷新进度有变化的开关，父窗口带 WS_CLIPCHILDREN，不会再带着整排按钮一起闪。
    for id in changed {
        if let Ok(ctrl) = GetDlgItem(Some(hwnd), id) {
            let _ = InvalidateRect(Some(ctrl), None, false);
        }
    }
    if preview_dirty {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
    if !need_more {
        let _ = KillTimer(Some(hwnd), TIMER_ANIM);
    }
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
                _ => ("取景与提示", GlyphKind::Frame),
            };
            let y = 70 + idx as i32 * 42;
            ui::draw_button(
                hdc,
                RECT { left: 12, top: y, right: 156, bottom: y + 36 },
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
            RECT { left: 192, top: 516, right: 280, bottom: 548 },
            "导入配置",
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
            RECT { left: 632, top: 16, right: 662, bottom: 44 },
            "×",
            res.font_btn,
            ButtonStyle::Ghost,
            false,
            false,
            false,
            false,
            ui::CANVAS,
            scale,
        );
        ui::draw_button(
            hdc,
            RECT { left: 476, top: 516, right: 564, bottom: 548 },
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
            RECT { left: 576, top: 516, right: 664, bottom: 548 },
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
                    RECT { left: 218, top: 121, right: 546, bottom: 139 },
                    ui::INK,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
                ui::draw_button(hdc, RECT { left: 566, top: 114, right: 644, bottom: 146 }, "浏览…", res.font_btn, ButtonStyle::Secondary, false, false, false, false, ui::CARD, scale);
                ui::draw_toggle(hdc, RECT { left: 598, top: 196, right: 644, bottom: 224 }, draft.autostart, false, false, false, ui::CARD, scale, if draft.autostart { 1.0 } else { 0.0 });
                ui::draw_toggle(hdc, RECT { left: 598, top: 248, right: 644, bottom: 276 }, draft.trim_memory, false, false, false, ui::CARD, scale, if draft.trim_memory { 1.0 } else { 0.0 });
                ui::draw_button(hdc, RECT { left: 510, top: 300, right: 586, bottom: 328 }, "清理缓存", res.font_btn, ButtonStyle::Secondary, false, false, false, false, ui::CARD, scale);
                ui::draw_toggle(hdc, RECT { left: 598, top: 300, right: 644, bottom: 328 }, draft.auto_clean_cache, false, false, false, ui::CARD, scale, if draft.auto_clean_cache { 1.0 } else { 0.0 });
                ui::draw_toggle(hdc, RECT { left: 598, top: 352, right: 644, bottom: 380 }, draft.copy_path, false, false, false, ui::CARD, scale, if draft.copy_path { 1.0 } else { 0.0 });
                ui::draw_toggle(hdc, RECT { left: 598, top: 404, right: 644, bottom: 432 }, draft.notify_saved, false, false, false, ui::CARD, scale, if draft.notify_saved { 1.0 } else { 0.0 });
                ui::draw_button(hdc, RECT { left: 492, top: 456, right: 584, bottom: 484 }, "检查更新", res.font_btn, ButtonStyle::Secondary, false, false, false, false, ui::CARD, scale);
                ui::draw_toggle(hdc, RECT { left: 598, top: 456, right: 644, bottom: 484 }, draft.auto_update, false, false, false, ui::CARD, scale, if draft.auto_update { 1.0 } else { 0.0 });
            }
            1 => {
                ui::draw_button(hdc, RECT { left: 292, top: 102, right: 396, bottom: 130 }, "PrtSc", res.font_btn, ButtonStyle::Secondary, false, false, false, false, ui::CARD, scale);
                ui::draw_button(hdc, RECT { left: 292, top: 140, right: 396, bottom: 168 }, "Shift + PrtSc", res.font_btn, ButtonStyle::Secondary, false, false, false, false, ui::CARD, scale);
                ui::draw_button(hdc, RECT { left: 536, top: 338, right: 612, bottom: 366 }, "关闭", res.font_btn, ButtonStyle::PillToggle { active: false }, false, false, false, false, ui::CARD, scale);
                let ms = draft.hold_stop_ms;
                let label = match ms {
                    500 => "长按 0.5 秒",
                    800 => "长按 0.8 秒",
                    1200 => "长按 1.2 秒",
                    _ => "按一下",
                };
                ui::draw_button(hdc, RECT { left: 536, top: 398, right: 644, bottom: 426 }, label, res.font_btn, ButtonStyle::PillToggle { active: ms > 0 }, false, false, false, false, ui::CARD, scale);
                for (i, (label, bit)) in [("Ctrl", MOD_CONTROL), ("Alt", MOD_ALT), ("Shift", MOD_SHIFT), ("Win", MOD_WIN)].iter().enumerate() {
                    let x = 406 + i as i32 * 61;
                    ui::draw_button(hdc, RECT { left: x, top: 102, right: x + 55, bottom: 130 }, label, res.font_btn, ButtonStyle::PillToggle { active: draft.start_mods & bit != 0 }, false, false, false, false, ui::CARD, scale);
                    ui::draw_button(hdc, RECT { left: x, top: 140, right: x + 55, bottom: 168 }, label, res.font_btn, ButtonStyle::PillToggle { active: draft.pause_mods & bit != 0 }, false, false, false, false, ui::CARD, scale);
                }
                for (i, (mode, glyph, title, sub)) in [
                    (TargetMode::Mouse, GlyphKind::Monitor, "全屏录制", "自动录光标所在屏幕"),
                    (TargetMode::Ask, GlyphKind::TargetAsk, "选择窗口或区域", "自动列出窗口或框选"),
                    (TargetMode::Last, GlyphKind::TargetLast, "沿用上次目标", "复用上次显示器或区域"),
                ]
                .iter()
                .enumerate()
                {
                    let x = 210 + i as i32 * 149;
                    ui::draw_target_card(hdc, RECT { left: x, top: 244, right: x + 138, bottom: 322 }, *glyph, title, sub, res.font_btn, res.font_sub, draft.target == *mode, false, false, false, ui::CARD, scale);
                }
            }
            2 => {
                render_combo_mock(&mut canvas, RECT { left: 254, top: 98, right: 418, bottom: 126 }, "60 FPS", res.font_body, true);
                render_combo_mock(&mut canvas, RECT { left: 482, top: 98, right: 644, bottom: 126 }, "原生分辨率", res.font_body, true);
                render_combo_mock(&mut canvas, RECT { left: 292, top: 170, right: 478, bottom: 198 }, "H.264（通用）", res.font_body, true);
                render_combo_mock(&mut canvas, RECT { left: 292, top: 206, right: 448, bottom: 234 }, "智能画质（推荐）", res.font_body, true);
                render_combo_mock(&mut canvas, RECT { left: 292, top: 364, right: 644, bottom: 392 }, "系统默认麦克风", res.font_body, draft.record_microphone);
                canvas.draw_text(res.font_body, "1920", RECT { left: 300, top: 139, right: 354, bottom: 157 }, ui::INK_DISABLED, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                canvas.draw_text(res.font_body, "1080", RECT { left: 396, top: 139, right: 450, bottom: 157 }, ui::INK_DISABLED, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                canvas.draw_text(res.font_body, "20", RECT { left: 466, top: 211, right: 516, bottom: 229 }, ui::INK_DISABLED, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                ui::draw_toggle(hdc, RECT { left: 598, top: 170, right: 644, bottom: 198 }, draft.record_cursor, false, false, false, ui::CARD, scale, if draft.record_cursor { 1.0 } else { 0.0 });
                ui::draw_toggle(hdc, RECT { left: 598, top: 280, right: 644, bottom: 308 }, draft.record_system_audio, false, false, false, ui::CARD, scale, if draft.record_system_audio { 1.0 } else { 0.0 });
                ui::draw_toggle(hdc, RECT { left: 598, top: 322, right: 644, bottom: 350 }, draft.record_microphone, false, false, false, ui::CARD, scale, if draft.record_microphone { 1.0 } else { 0.0 });
            }
            _ => {
                ui::draw_toggle(hdc, RECT { left: 598, top: 218, right: 644, bottom: 246 }, draft.show_border, false, false, false, ui::CARD, scale, if draft.show_border { 1.0 } else { 0.0 });
                ui::draw_toggle(hdc, RECT { left: 598, top: 266, right: 644, bottom: 294 }, draft.record_border, false, !draft.show_border, false, ui::CARD, scale, if draft.record_border { 1.0 } else { 0.0 });
                ui::draw_toggle(hdc, RECT { left: 598, top: 314, right: 644, bottom: 342 }, draft.record_control_bar, false, !draft.show_border, false, ui::CARD, scale, if draft.record_control_bar { 1.0 } else { 0.0 });
                ui::draw_toggle(hdc, RECT { left: 598, top: 362, right: 644, bottom: 390 }, draft.sound_effects, false, false, false, ui::CARD, scale, if draft.sound_effects { 1.0 } else { 0.0 });
                let border_text = match draft.border_width {
                    recframe_core::settings::BorderWidth::Thin => "细（2 像素）",
                    recframe_core::settings::BorderWidth::Normal => "标准（3.5 像素）",
                    recframe_core::settings::BorderWidth::Thick => "粗（6 像素）",
                };
                render_combo_mock(&mut canvas, RECT { left: 500, top: 416, right: 644, bottom: 444 }, border_text, res.font_body, true);
                let sound_text = match draft.sound_style {
                    recframe_core::settings::SoundStyle::Soft => "柔和（默认）",
                    recframe_core::settings::SoundStyle::Chime => "双音提示",
                    recframe_core::settings::SoundStyle::System => "系统提示音",
                };
                render_combo_mock(&mut canvas, RECT { left: 470, top: 464, right: 644, bottom: 492 }, sound_text, res.font_body, true);
            }
        }

        {
            let ic = 26i32;
            let brand = ui::render_brand_pixels(ic, ui::BRAND_IDLE, false);
            let ix = 22i32;
            let iy = 21i32;
            for py in 0..ic {
                for px in 0..ic {
                    let p = brand.pixels[(py * ic + px) as usize];
                    let a = ((p >> 24) & 0xFF) as f32 / 255.0;
                    if a > 0.002 {
                        let c = (((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8);
                        canvas.surface.blend_opaque(ix + px, iy + py, c, a);
                    }
                }
            }
            canvas.draw_text(
                res.font_brand,
                "RECFrame",
                RECT { left: 22 + ic + 8, top: 13, right: 156, bottom: 38 },
                ui::INK,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            canvas.draw_text(
                res.font_sub,
                &format!("v{}", env!("CARGO_PKG_VERSION")),
                RECT { left: 22 + ic + 9, top: 38, right: 156, bottom: 56 },
                ui::INK_SUB,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }
        canvas.read_back_pixels();
        {
            let ic = 26i32;
            let brand = ui::render_brand_pixels(ic, ui::BRAND_IDLE, false);
            let ix = 22i32;
            let iy = 21i32;
            for py in 0..ic {
                for px in 0..ic {
                    let p = brand.pixels[(py * ic + px) as usize];
                    let a = ((p >> 24) & 0xFF) as f32 / 255.0;
                    if a > 0.002 {
                        let c = (((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8);
                        canvas.surface.blend_opaque(ix + px, iy + py, c, a);
                    }
                }
            }
        }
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
