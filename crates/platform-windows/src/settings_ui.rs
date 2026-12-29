//! 原生 Win32 设置窗口：单画布双缓冲、紧凑 720×560 布局、自绘下拉与按需保存。

use std::ffi::c_void;
use std::sync::Mutex;

use recframe_core::log;
use recframe_core::settings::{
    BitrateMode, FpsMode, KeyCombo, ResolutionMode, Settings, TargetMode, VideoCodec, BITRATE_CHOICES, BorderWidth,
    FPS_CHOICES, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, RESOLUTION_CHOICES, SoundStyle,
};
use windows::core::{BOOL, PCWSTR};

#[link(name = "user32")]
extern "system" {
    fn GetDoubleClickTime() -> u32;
}

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, InvalidateRect, RedrawWindow, ScreenToClient,
    SetBkColor, SetTextColor, UpdateWindow, HBRUSH, HDC, HFONT, HGDIOBJ, PAINTSTRUCT, DT_CENTER, DT_END_ELLIPSIS,
    DT_LEFT, DT_SINGLELINE, DT_TOP, DT_VCENTER, DT_WORDBREAK, RDW_INVALIDATE, RDW_UPDATENOW,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetCapture, GetKeyState, IsWindowEnabled, RegisterHotKey, ReleaseCapture, SetCapture, SetFocus,
    TrackMouseEvent, UnregisterHotKey, HOT_KEY_MODIFIERS, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL,
    VK_DOWN, VK_ESCAPE, VK_LWIN, VK_MENU, VK_RETURN, VK_RWIN, VK_SHIFT,
    VK_TAB, VK_UP,
};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, IShellItem, ShellExecuteW, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST,
    FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, GetClientRect, GetDlgItem, GetSystemMetrics, GetWindowTextLengthW,
    GetWindowTextW, IsDialogMessageW, LoadCursorW, RegisterClassExW, SendMessageW, SetCursor,
    SetForegroundWindow, SetTimer, KillTimer, SetWindowPos, SetWindowTextW, ShowWindow, DC_HASDEFID, DM_GETDEFID, DM_SETDEFID, EN_CHANGE,
    EN_KILLFOCUS, EN_SETFOCUS, ES_AUTOHSCROLL, HICON, HMENU, HTCAPTION, HTCLIENT, IDC_ARROW, IDC_HAND, MSG,
    SM_CXICON, SM_CXSMICON, SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE, SW_MINIMIZE, SW_SHOW, SW_SHOWNORMAL, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_CHAR, WM_CLOSE, WM_COMMAND, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_DESTROY, WM_ERASEBKGND,
    WM_CAPTURECHANGED, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_NCHITTEST, WM_PAINT, WM_SETCURSOR,
    WM_SYSKEYDOWN, WM_SIZE, WM_TIMER, WNDCLASSEXW,
    WS_CHILD, WS_CLIPCHILDREN, WS_MINIMIZEBOX, WS_POPUP, WS_TABSTOP,
};
use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, HWND_NOTOPMOST, HWND_TOPMOST, IsIconic,
    SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_RESTORE,
};

use crate::audio;
use crate::modal::{self, ModalAction, ModalRole};
use crate::recorder;
use crate::sound::{self, Cue};
use crate::ui::{self, DibCanvas, Surface};
use crate::win::wide;

const SETTINGS_CLASS: &str = "RECFrameSettings";
const SITE_URL: &str = "https://sysyqy.github.io/recframe/";
const HOTKEY_PROBE_ID: i32 = 0x7FFE;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_SYSCHAR: u32 = 0x0106;
const EM_SETMARGINS: u32 = 0x00D3;
const WM_SETFONT: u32 = 0x0030;
const EC_LEFTMARGIN: usize = 0x0001;
const EC_RIGHTMARGIN: usize = 0x0002;

pub(crate) const WIN_W: i32 = 780;
pub(crate) const WIN_H: i32 = 560;
pub(crate) const CONTENT_X: i32 = 190;
const PAD_R: i32 = 14;
const ROW_H: i32 = 44;
const PAGE3_AUDIO_CARD_Y: i32 = 386;
const PAGE3_MIC_ROW_Y: i32 = 430;
const PAGE2_CURSOR_ROW_H: i32 = 44;

pub(crate) fn hold_stop_label(ms: u32) -> String {
    recframe_core::settings::hold_stop_label(ms)
}

pub(crate) fn normalize_hold_stop(ms: u32) -> u32 {
    recframe_core::settings::nearest_hold_stop_ms(ms)
}

/// 工作区单位为物理像素，这里除以 DPI 缩放后夹紧逻辑窗口，保证不越出屏幕。
pub(crate) fn clamped_settings_size(work_w: i32, work_h: i32, scale: f32) -> (i32, i32) {
    let s = scale.max(1.0);
    let avail_w = ((work_w as f32 / s).floor() as i32 - 32).max(320);
    let avail_h = ((work_h as f32 / s).floor() as i32 - 32).max(320);
    let min_w = 660.min(avail_w);
    let min_h = 500.min(avail_h);
    let w = WIN_W.min(avail_w).max(min_w);
    let h = WIN_H.min(avail_h).max(min_h);
    (w, h)
}

pub(crate) fn border_preview_px(width: BorderWidth, scale: f32) -> f32 {
    width.px() * scale.max(1.0)
}

const TIMER_UI_ANIM: usize = 101;
const TIMER_BRAND_CLICK: usize = 102;
const TIMER_TARGET_THUMB: usize = 103;
const THUMB_REFRESH_MS: u32 = 3000;
const SAVE_ANIM_MS: f32 = 160.0;
const EGG_ANIM_MS: f32 = 350.0;

const TOGGLE_IDS: [i32; 14] = [
    ID_AUTOSTART,
    ID_AUTO_UPDATE,
    ID_TRIM,
    ID_AUTO_CLEAN,
    ID_COPY_PATH,
    ID_NOTIFY_SAVED,
    ID_COUNTDOWN,
    ID_RECORD_CURSOR,
    ID_SHOW_BORDER,
    ID_RECORD_BORDER,
    ID_RECORD_BAR,
    ID_SOUND_EFFECTS,
    ID_SOUND_SYSTEM,
    ID_MIC,
];

fn toggle_index(id: i32) -> Option<usize> {
    TOGGLE_IDS.iter().position(|&v| v == id)
}

fn toggle_anims_from_draft(draft: &DraftState) -> [f32; 14] {
    let mut out = [0.0f32; 14];
    for (i, &id) in TOGGLE_IDS.iter().enumerate() {
        out[i] = if toggle_checked(draft, id) { 1.0 } else { 0.0 };
    }
    out
}

fn damp(current: f32, target: f32, rate: f32, dt_s: f32) -> f32 {
    let factor = 1.0 - (-rate * dt_s.max(0.0)).exp();
    current + (target - current) * factor
}

fn lerp_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    (
        (a.0 as f32 + (b.0 as f32 - a.0 as f32) * t).round().clamp(0.0, 255.0) as u8,
        (a.1 as f32 + (b.1 as f32 - a.1 as f32) * t).round().clamp(0.0, 255.0) as u8,
        (a.2 as f32 + (b.2 as f32 - a.2 as f32) * t).round().clamp(0.0, 255.0) as u8,
    )
}

fn reduce_motion() -> bool {
    unsafe {
        let mut animate = BOOL(1);
        let ok = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut animate as *mut BOOL as *mut c_void),
            Default::default(),
        );
        ok.is_ok() && !animate.as_bool()
    }
}

fn move_toward(v: f32, target: f32, step: f32) -> f32 {
    if v < target {
        (v + step).min(target)
    } else {
        (v - step).max(target)
    }
}

fn settle_save_anim(dirty: bool, reduced_motion: bool, current: f32) -> f32 {
    if reduced_motion {
        if dirty { 1.0 } else { 0.0 }
    } else {
        current
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let u = 1.0 - t;
    1.0 - u * u * u
}

// ---------------------------------------------------------------------------
// 控件 ID
// ---------------------------------------------------------------------------

const ID_DIR_EDIT: i32 = 1001;
const ID_CAPTURE_START: i32 = 1210;
const ID_CAPTURE_PAUSE: i32 = 1211;
const ID_TARGET_MOUSE: i32 = 1101;
const ID_COUNTDOWN: i32 = 1201;
const ID_COUNTDOWN_EDIT: i32 = 1202;
const ID_HOLD_STOP: i32 = 1203;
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
const ID_COPY_PATH: i32 = 1605;
const ID_NOTIFY_SAVED: i32 = 1606;
const ID_AUTO_UPDATE: i32 = 1607;
const ID_SAVE: i32 = 1;

const EDIT_IDS: [i32; 5] = [
    ID_DIR_EDIT,
    ID_CUSTOM_W,
    ID_CUSTOM_H,
    ID_CUSTOM_BITRATE,
    ID_COUNTDOWN_EDIT,
];

#[cfg(test)]
pub(crate) fn dropdown_option_count(id: i32, mic_count: usize) -> usize {
    match id {
        ID_FPS => FPS_CHOICES.len() + 1,
        ID_RESOLUTION => RESOLUTION_CHOICES.len() + 2,
        ID_CODEC => 2,
        ID_BITRATE => BITRATE_CHOICES.len() + 2,
        ID_MIC_DEVICE => 1 + mic_count,
        ID_HOLD_STOP => recframe_core::settings::HOLD_STOP_CHOICES.len(),
        ID_BORDER_WIDTH => 3,
        ID_SOUND_STYLE => SoundStyle::all().len(),
        ID_TARGET_MOUSE => 3,
        _ => 0,
    }
}

// ---------------------------------------------------------------------------
// 草稿与界面状态
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct DraftState {
    target: TargetMode,
    countdown_on: bool,
    countdown_secs: u32,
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
    border_width: BorderWidth,
    sound_style: SoundStyle,
    fps_idx: usize,
    res_idx: i32,
    codec: VideoCodec,
    bitrate_idx: i32,
    mic_idx: usize,
    custom_w: u32,
    custom_h: u32,
    custom_bitrate: u32,
    last_target_text: String,
    key_hint: String,
}

impl DraftState {
    fn from_settings(s: &Settings, mic_idx: usize) -> Self {
        let fps_idx = match s.fps {
            FpsMode::FollowRefresh => FPS_CHOICES.len(),
            FpsMode::Fixed(fps) => FPS_CHOICES.iter().position(|v| *v == fps).unwrap_or(0),
        };
        let (res_idx, custom_w, custom_h) = match s.resolution {
            ResolutionMode::Native => (0, 1920, 1080),
            ResolutionMode::Height(h) => {
                let idx = RESOLUTION_CHOICES.iter().position(|v| *v == h).map(|p| p as i32 + 1).unwrap_or(0);
                (idx, 1920, 1080)
            }
            ResolutionMode::Custom { max_width, max_height } => {
                (RESOLUTION_CHOICES.len() as i32 + 1, max_width, max_height)
            }
        };
        let (bitrate_idx, custom_bitrate) = match s.bitrate {
            BitrateMode::Auto => (0, 20),
            BitrateMode::FixedMbps(mbps) => match BITRATE_CHOICES.iter().position(|v| *v == mbps) {
                Some(pos) => (pos as i32 + 1, mbps),
                None => (BITRATE_CHOICES.len() as i32 + 1, mbps),
            },
        };
        let last_target_text = match s.last_target {
            Some(saved) => format!("上次目标：{}", saved.describe()),
            None => "上次目标：还没有记录".to_string(),
        };
        let mut draft = Self {
            target: s.target,
            countdown_on: s.countdown_seconds > 0,
            countdown_secs: if s.countdown_seconds > 0 { s.countdown_seconds } else { 5 },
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
            hold_stop_ms: normalize_hold_stop(s.hold_stop_ms),
            border_width: s.border_width,
            sound_style: s.sound_style,
            fps_idx,
            res_idx,
            codec: s.codec,
            bitrate_idx,
            mic_idx,
            custom_w,
            custom_h,
            custom_bitrate,
            last_target_text,
            key_hint: String::new(),
        };
        draft.update_hints(s);
        draft
    }

    fn fps_mode(&self) -> FpsMode {
        if self.fps_idx < FPS_CHOICES.len() {
            FpsMode::Fixed(FPS_CHOICES[self.fps_idx])
        } else {
            FpsMode::FollowRefresh
        }
    }

    fn resolution_mode(&self) -> ResolutionMode {
        if self.res_idx >= 1 && (self.res_idx as usize) <= RESOLUTION_CHOICES.len() {
            ResolutionMode::Height(RESOLUTION_CHOICES[(self.res_idx - 1) as usize])
        } else if self.res_idx == RESOLUTION_CHOICES.len() as i32 + 1 {
            ResolutionMode::Custom {
                max_width: self.custom_w.clamp(320, 16384),
                max_height: self.custom_h.clamp(240, 16384),
            }
        } else {
            ResolutionMode::Native
        }
    }

    fn bitrate_mode(&self) -> BitrateMode {
        if self.bitrate_idx <= 0 {
            BitrateMode::Auto
        } else if (self.bitrate_idx as usize) <= BITRATE_CHOICES.len() {
            BitrateMode::FixedMbps(BITRATE_CHOICES[(self.bitrate_idx - 1) as usize])
        } else {
            BitrateMode::FixedMbps(self.custom_bitrate.clamp(1, 200))
        }
    }

    fn resolution_custom(&self) -> bool {
        self.res_idx == RESOLUTION_CHOICES.len() as i32 + 1
    }

    fn bitrate_custom(&self) -> bool {
        self.bitrate_idx == BITRATE_CHOICES.len() as i32 + 1
    }

    fn update_hints(&mut self, current: &Settings) {
        self.key_hint = key_conflict_text(self, current);
    }
}

struct Resources {
    font_brand: HFONT,
    font_title: HFONT,
    font_group: HFONT,
    font_body: HFONT,
    font_sub: HFONT,
    font_btn: HFONT,
    font_nav_active: HFONT,
    brush_input: HBRUSH,
    brush_input_disabled: HBRUSH,
    brush_bg: HBRUSH,
    icon_small: HICON,
    icon_big: HICON,
}

impl Resources {
    fn new(dpi: i32) -> Self {
        unsafe {
            Self {
                font_brand: ui::make_font_face(dpi, 15.0, 600, ui::FONT_READER),
                font_title: ui::make_font_face(dpi, 19.0, 600, ui::FONT_SERIF),
                font_group: ui::make_font_face(dpi, 11.5, 600, ui::FONT_SERIF),
                font_body: ui::make_font_face(dpi, 12.5, 400, ui::FONT_SERIF),
                font_sub: ui::make_font_face(dpi, 10.5, 400, ui::FONT_SERIF),
                font_btn: ui::make_font_face(dpi, 12.0, 500, ui::FONT_SERIF),
                font_nav_active: ui::make_font_face(dpi, 12.5, 600, ui::FONT_SERIF),
                brush_input: CreateSolidBrush(ui::colorref(ui::INPUT)),
                brush_input_disabled: CreateSolidBrush(ui::colorref(ui::INPUT_DISABLED)),
                brush_bg: CreateSolidBrush(ui::colorref(ui::CANVAS)),
                icon_small: ui::create_brand_icon(GetSystemMetrics(SM_CXSMICON).max(16), ui::ACCENT, false),
                icon_big: ui::create_brand_icon(GetSystemMetrics(SM_CXICON).max(32), ui::ACCENT, false),
            }
        }
    }
}

impl Drop for Resources {
    fn drop(&mut self) {
        unsafe {
            for font in [
                self.font_brand,
                self.font_title,
                self.font_group,
                self.font_body,
                self.font_sub,
                self.font_btn,
                self.font_nav_active,
            ] {
                if !font.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(font.0));
                }
            }
            for brush in [self.brush_input, self.brush_input_disabled, self.brush_bg] {
                if !brush.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(brush.0));
                }
            }
            for icon in [self.icon_small, self.icon_big] {
                if !icon.0.is_null() {
                    let _ = DestroyIcon(icon);
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Brand,
    Minimize,
    Close,
    Nav(usize),
    Save,
    Dropdown(i32),
    Toggle(i32),
    Edit(i32),
    KeyCapture(i32),
    Browse,
    CleanCache,
    CheckUpdate,
}

struct Backbuffer(Option<DibCanvas>);
unsafe impl Send for Backbuffer {}
unsafe impl Sync for Backbuffer {}
static BACKBUFFER: Mutex<Backbuffer> = Mutex::new(Backbuffer(None));
static BRAND_CACHE: Mutex<(i32, Vec<u32>)> = Mutex::new((0, Vec::new()));

struct UiState {
    hwnd: HWND,
    current: Settings,
    draft: DraftState,
    mic_ids: Vec<String>,
    mic_names: Vec<String>,
    page: usize,
    scale: f32,
    logical_w: i32,
    logical_h: i32,
    res: Resources,
    hover: Option<Action>,
    pressed: Option<Action>,
    open_dropdown: Option<i32>,
    dropdown_highlight: usize,
    focus_edit: Option<i32>,
    capture_slot: Option<i32>,
    last_brand_click: Option<std::time::Instant>,
    dirty: bool,
    suppress_change: bool,
    target_thumb: Option<crate::targets::Thumb>,
    save_anim: f32,
    egg_anim: f32,
    nav_y_anim: f32,
    toggle_anims: [f32; 14],
    dropdown_anim: f32,
    last_anim_tick: std::time::Instant,
    brand_armed: bool,
    source_w: u32,
    source_h: u32,
    source_hz: u32,
}

unsafe impl Send for UiState {}

static UI: Mutex<Option<UiState>> = Mutex::new(None);

pub fn is_open() -> bool {
    UI.lock().ok().map(|guard| guard.is_some()).unwrap_or(false)
}

/// 更新按钮状态变化后请调用：让打开中的设置窗重画“检查更新 / 检查中…”。
pub fn refresh_update_button() {
    if let Ok(guard) = UI.lock() {
        if let Some(st) = guard.as_ref() {
            unsafe { invalidate(st.hwnd); }
        }
    }
}

pub fn window() -> Option<HWND> {
    UI.lock().ok().and_then(|guard| guard.as_ref().map(|state| state.hwnd))
}

/// 给设置窗内的模态弹窗生成一张当前页面的底图，弹窗在其上压暗后画卡片，避免背景变成一片空白。
pub(crate) fn modal_backdrop(w: i32, h: i32) -> Option<Vec<u32>> {
    let guard = UI.lock().ok()?;
    let st = guard.as_ref()?;
    let mut canvas = DibCanvas::new(w, h)?;
    let view = View {
        page: st.page,
        hover: None,
        pressed: None,
        open_dropdown: None,
        dropdown_highlight: 0,
        capture_slot: None,
        focus_edit: None,
        dirty: st.dirty,
        save_anim: st.save_anim,
        egg_anim: 0.0,
        nav_y_anim: st.nav_y_anim,
        toggle_anims: st.toggle_anims,
        dropdown_anim: st.dropdown_anim,
        source_w: st.source_w,
        source_h: st.source_h,
        source_hz: st.source_hz,
        mic_names: &st.mic_names,
        preview: None,
        target_thumb: st.target_thumb.as_ref(),
    };
    paint_settings_ui(&mut canvas, &st.draft, &st.res, st.scale, &view);
    canvas.read_back_pixels();
    Some(canvas.surface.pixels.clone())
}

pub fn show_startup_hotkey_error(message: String) {
    let Ok(mut guard) = UI.lock() else { return };
    let Some(state) = guard.as_mut() else { return };
    state.page = 1;
    state.draft.key_hint = message;
    unsafe { invalidate(state.hwnd) };
}

pub fn focus() {
    let hwnd = UI.lock().ok().and_then(|guard| guard.as_ref().map(|state| state.hwnd));
    if let Some(hwnd) = hwnd {
        unsafe { activate_window(hwnd); }
    }
}

/// 把设置窗口恢复到前台：处理最小化、跨线程前台锁，并以短暂置顶保证窗口不被其他窗口压住。
pub(crate) unsafe fn activate_window(hwnd: HWND) {
    if IsIconic(hwnd).as_bool() {
        let _ = ShowWindow(hwnd, SW_RESTORE);
    } else {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
    let fg = GetForegroundWindow();
    let fg_thread = if fg.0.is_null() { 0 } else { GetWindowThreadProcessId(fg, None) };
    let cur_thread = GetCurrentThreadId();
    let attached = fg_thread != 0 && fg_thread != cur_thread && AttachThreadInput(cur_thread, fg_thread, true).as_bool();
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
    let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
    let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
    let _ = BringWindowToTop(hwnd);
    let _ = SetForegroundWindow(hwnd);
    let _ = SetFocus(Some(hwnd));
    if attached {
        let _ = AttachThreadInput(cur_thread, fg_thread, false);
    }
}

// ---------------------------------------------------------------------------
// 逻辑布局
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Frame {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Frame {
    const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x as f32 && px < (self.x + self.w) as f32 && py >= self.y as f32 && py < (self.y + self.h) as f32
    }

    fn right(self) -> i32 {
        self.x + self.w
    }

    fn bottom(self) -> i32 {
        self.y + self.h
    }
}

fn content_right(w: i32) -> i32 {
    w - 22
}

fn brand_rect() -> Frame {
    Frame::new(12, 18, 144, 36)
}

fn nav_rect(index: usize) -> Frame {
    Frame::new(10, 74 + index as i32 * 38, 148, 34)
}

fn minimize_rect(w: i32) -> Frame {
    Frame::new(w - 80, 12, 32, 32)
}

fn close_rect(w: i32) -> Frame {
    Frame::new(w - 44, 12, 32, 32)
}

fn save_rect(h: i32) -> Frame {
    Frame::new(12, h - 70, 144, 34)
}

fn toggle_zone(right: i32, row_y: i32, row_h: i32) -> Frame {
    Frame::new(right - 52, row_y + (row_h - 30) / 2, 52, 30)
}

fn small_button_before_toggle(right: i32, row_y: i32, w: i32) -> Frame {
    Frame::new(right - 52 - 10 - w, row_y + (ROW_H - 28) / 2, w, 28)
}

fn page0_browse_rect() -> Frame {
    let right = content_right(WIN_W) - PAD_R;
    Frame::new(right - 76, 88, 76, 28)
}

fn page0_dir_field() -> Frame {
    let browse = page0_browse_rect();
    Frame::new(310, 88, browse.x - 12 - 310, 28)
}

/// 快捷键整组显示在一个捕获按钮里，修饰键不再单独摆在外面。
fn page1_key_rect(row_y: i32) -> Frame {
    let right = content_right(WIN_W) - PAD_R;
    Frame::new(right - 240, row_y + 8, 240, 28)
}

fn page2_thumb_outer() -> Frame {
    Frame::new(CONTENT_X + PAD_R, 124, 196, 110)
}

fn page2_thumb_inner() -> Frame {
    Frame::new(CONTENT_X + PAD_R + 2, 126, 192, 108)
}

fn page2_target_dropdown(w: i32) -> Frame {
    Frame::new(content_right(w) - PAD_R - 184, 88, 184, 28)
}

fn page1_countdown_edit() -> Frame {
    Frame::new(558, 208, 48, 28)
}

fn page1_hold_dropdown(w: i32) -> Frame {
    Frame::new(content_right(w) - PAD_R - 130, 252, 130, 28)
}

fn page2_row_y(i: i32) -> i32 {
    260 + i * 36
}

fn volume_hint_for(draft: &DraftState, source_w: u32, source_h: u32, source_hz: u32) -> String {
    let (width, height) = recframe_core::settings::output_size(source_w, source_h, draft.resolution_mode());
    let fps = draft.fps_mode().requested(source_hz);
    let bps = draft
        .bitrate_mode()
        .target_bps_for(draft.codec, width, height, fps) as f64;
    let audio = if draft.record_system_audio || draft.record_microphone {
        1.44
    } else {
        0.0
    };
    let mb_per_min = bps * 60.0 / 8.0 / 1_000_000.0 + audio;
    if mb_per_min >= 100.0 {
        format!("约 {mb_per_min:.0} MB/分钟")
    } else {
        format!("约 {mb_per_min:.1} MB/分钟")
    }
}

fn page2_fps_dropdown(w: i32) -> Frame {
    Frame::new(content_right(w) - PAD_R - 174, page2_row_y(0) + 5, 174, 28)
}

fn page2_res_dropdown(w: i32) -> Frame {
    Frame::new(content_right(w) - PAD_R - 168, page2_row_y(1) + 5, 168, 28)
}

fn page2_custom_w() -> Frame {
    Frame::new(542, page2_row_y(2) + 5, 62, 28)
}

fn page2_custom_h() -> Frame {
    Frame::new(622, page2_row_y(2) + 5, 62, 28)
}

fn page2_codec_dropdown(w: i32) -> Frame {
    Frame::new(content_right(w) - PAD_R - 168, page2_row_y(3) + 5, 168, 28)
}

fn page2_bitrate_dropdown(w: i32) -> Frame {
    Frame::new(content_right(w) - PAD_R - 148, page2_row_y(4) + 5, 148, 28)
}

fn page2_bitrate_edit() -> Frame {
    Frame::new(432, page2_row_y(4) + 5, 52, 28)
}

fn page3_border_dropdown() -> Frame {
    Frame::new(306, 263, 170, 28)
}

// 声音与取景页右侧四个开关等距排在一张 230 高的卡片内，和左侧预览卡上下对齐。
fn page3_toggle_row(index: i32) -> i32 {
    88 + index * 52
}

fn page3_toggle_h() -> i32 {
    52
}

fn page3_sound_dropdown(w: i32) -> Frame {
    Frame::new(content_right(w) - PAD_R - 184, 328, 184, 28)
}

fn page3_mic_dropdown(w: i32) -> Frame {
    Frame::new(content_right(w) - PAD_R - 190, 478, 190, 28)
}

fn edit_inner(field: Frame) -> Frame {
    // 原生单行 EDIT 的文字贴控件顶部排，不是按整框垂直居中；把控件收矮并略往下挪，让文字基线和标签、按钮对齐。
    let edit_h = 20.min(field.h);
    let edit_y = field.y + ((field.h - edit_h) / 2).max(0) + 2;
    Frame::new(field.x + 6, edit_y, (field.w - 12).max(10), edit_h)
}

fn dropdown_rect(page: usize, id: i32, w: i32) -> Option<Frame> {
    match (page, id) {
        (1, ID_HOLD_STOP) => Some(page1_hold_dropdown(w)),
        (2, ID_TARGET_MOUSE) => Some(page2_target_dropdown(w)),
        (2, ID_FPS) => Some(page2_fps_dropdown(w)),
        (2, ID_RESOLUTION) => Some(page2_res_dropdown(w)),
        (2, ID_CODEC) => Some(page2_codec_dropdown(w)),
        (2, ID_BITRATE) => Some(page2_bitrate_dropdown(w)),
        (3, ID_BORDER_WIDTH) => Some(page3_border_dropdown()),
        (3, ID_SOUND_STYLE) => Some(page3_sound_dropdown(w)),
        (3, ID_MIC_DEVICE) => Some(page3_mic_dropdown(w)),
        _ => None,
    }
}

#[allow(dead_code)]
fn toggle_checked(draft: &DraftState, id: i32) -> bool {
    match id {
        ID_AUTOSTART => draft.autostart,
        ID_TRIM => draft.trim_memory,
        ID_AUTO_CLEAN => draft.auto_clean_cache,
        ID_RECORD_CURSOR => draft.record_cursor,
        ID_SOUND_SYSTEM => draft.record_system_audio,
        ID_MIC => draft.record_microphone,
        ID_SHOW_BORDER => draft.show_border,
        ID_RECORD_BORDER => draft.record_border,
        ID_RECORD_BAR => draft.record_control_bar,
        ID_SOUND_EFFECTS => draft.sound_effects,
        ID_COPY_PATH => draft.copy_path,
        ID_NOTIFY_SAVED => draft.notify_saved,
        ID_AUTO_UPDATE => draft.auto_update,
        ID_COUNTDOWN => draft.countdown_on,
        _ => false,
    }
}

fn toggle_disabled(draft: &DraftState, id: i32) -> bool {
    match id {
        ID_RECORD_BORDER | ID_RECORD_BAR => !draft.show_border,
        _ => false,
    }
}

fn toggle_draft(draft: &mut DraftState, id: i32) -> bool {
    if toggle_disabled(draft, id) {
        return false;
    }
    match id {
        ID_AUTOSTART => draft.autostart = !draft.autostart,
        ID_TRIM => draft.trim_memory = !draft.trim_memory,
        ID_AUTO_CLEAN => draft.auto_clean_cache = !draft.auto_clean_cache,
        ID_RECORD_CURSOR => draft.record_cursor = !draft.record_cursor,
        ID_SOUND_SYSTEM => draft.record_system_audio = !draft.record_system_audio,
        ID_MIC => draft.record_microphone = !draft.record_microphone,
        ID_SHOW_BORDER => draft.show_border = !draft.show_border,
        ID_RECORD_BORDER => draft.record_border = !draft.record_border,
        ID_RECORD_BAR => draft.record_control_bar = !draft.record_control_bar,
        ID_SOUND_EFFECTS => draft.sound_effects = !draft.sound_effects,
        ID_COPY_PATH => draft.copy_path = !draft.copy_path,
        ID_NOTIFY_SAVED => draft.notify_saved = !draft.notify_saved,
        ID_AUTO_UPDATE => draft.auto_update = !draft.auto_update,
        ID_COUNTDOWN => draft.countdown_on = !draft.countdown_on,
        _ => return false,
    }
    true
}

// ---------------------------------------------------------------------------
// 命中区域
// ---------------------------------------------------------------------------

fn hit_zones(st: &UiState) -> Vec<(Frame, Action)> {
    let w = st.logical_w;
    let h = st.logical_h;
    let right = content_right(w) - PAD_R;
    let mut z = Vec::with_capacity(48);
    z.push((minimize_rect(w), Action::Minimize));
    z.push((close_rect(w), Action::Close));
    z.push((brand_rect(), Action::Brand));
    for i in 0..4 {
        z.push((nav_rect(i), Action::Nav(i)));
    }
    if st.dirty {
        z.push((save_rect(h), Action::Save));
    }

    match st.page {
        0 => {
            z.push((page0_dir_field(), Action::Edit(ID_DIR_EDIT)));
            z.push((page0_browse_rect(), Action::Browse));
            let card2 = 152;
            z.push((toggle_zone(right, card2, ROW_H), Action::Toggle(ID_AUTOSTART)));
            z.push((small_button_before_toggle(right, card2 + ROW_H, 84), Action::CheckUpdate));
            z.push((toggle_zone(right, card2 + ROW_H, ROW_H), Action::Toggle(ID_AUTO_UPDATE)));
            let card3 = 264;
            z.push((toggle_zone(right, card3, ROW_H), Action::Toggle(ID_TRIM)));
            z.push((small_button_before_toggle(right, card3 + ROW_H, 84), Action::CleanCache));
            z.push((toggle_zone(right, card3 + ROW_H, ROW_H), Action::Toggle(ID_AUTO_CLEAN)));
            z.push((toggle_zone(right, card3 + 2 * ROW_H, ROW_H), Action::Toggle(ID_COPY_PATH)));
            z.push((toggle_zone(right, card3 + 3 * ROW_H, ROW_H), Action::Toggle(ID_NOTIFY_SAVED)));
        }
        1 => {
            // 修饰键由按键录制时一并捕获；胶囊仅作只读展示，不再作为可点击开关。
            z.push((page1_key_rect(76), Action::KeyCapture(ID_CAPTURE_START)));
            z.push((page1_key_rect(120), Action::KeyCapture(ID_CAPTURE_PAUSE)));
            if st.draft.countdown_on {
                z.push((page1_countdown_edit(), Action::Edit(ID_COUNTDOWN_EDIT)));
            }
            z.push((toggle_zone(right, 200, ROW_H), Action::Toggle(ID_COUNTDOWN)));
            z.push((page1_hold_dropdown(w), Action::Dropdown(ID_HOLD_STOP)));
        }
        2 => {
            z.push((page2_target_dropdown(w), Action::Dropdown(ID_TARGET_MOUSE)));
            z.push((page2_fps_dropdown(w), Action::Dropdown(ID_FPS)));
            z.push((page2_res_dropdown(w), Action::Dropdown(ID_RESOLUTION)));
            if st.draft.resolution_custom() {
                z.push((page2_custom_w(), Action::Edit(ID_CUSTOM_W)));
                z.push((page2_custom_h(), Action::Edit(ID_CUSTOM_H)));
            }
            z.push((page2_codec_dropdown(w), Action::Dropdown(ID_CODEC)));
            z.push((page2_bitrate_dropdown(w), Action::Dropdown(ID_BITRATE)));
            if st.draft.bitrate_custom() {
                z.push((page2_bitrate_edit(), Action::Edit(ID_CUSTOM_BITRATE)));
            }
            z.push((toggle_zone(right, page2_row_y(5), PAGE2_CURSOR_ROW_H), Action::Toggle(ID_RECORD_CURSOR)));
        }
        _ => {
            let r_right = 502 + 256 - PAD_R;
            for (row, id) in [
                (page3_toggle_row(0), ID_SHOW_BORDER),
                (page3_toggle_row(1), ID_RECORD_BORDER),
                (page3_toggle_row(2), ID_RECORD_BAR),
                (page3_toggle_row(3), ID_SOUND_EFFECTS),
            ] {
                if !toggle_disabled(&st.draft, id) {
                    z.push((toggle_zone(r_right, row, page3_toggle_h()), Action::Toggle(id)));
                }
            }
            z.push((page3_border_dropdown(), Action::Dropdown(ID_BORDER_WIDTH)));
            z.push((page3_sound_dropdown(w), Action::Dropdown(ID_SOUND_STYLE)));
            z.push((toggle_zone(right, PAGE3_AUDIO_CARD_Y, ROW_H), Action::Toggle(ID_SOUND_SYSTEM)));
            z.push((toggle_zone(right, PAGE3_MIC_ROW_Y, ROW_H), Action::Toggle(ID_MIC)));
            if st.draft.record_microphone {
                z.push((page3_mic_dropdown(w), Action::Dropdown(ID_MIC_DEVICE)));
            }
        }
    }
    z
}

fn hit_test(st: &UiState, x: f32, y: f32) -> Option<Action> {
    hit_zones(st).into_iter().find(|(frame, _)| frame.contains(x, y)).map(|(_, action)| action)
}

// ---------------------------------------------------------------------------
// 窗口创建
// ---------------------------------------------------------------------------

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

        let style = WS_POPUP | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let title = wide("RECFrame");
        let work = ui::monitor_work_rect_under_cursor();
        let ex_style = WINDOW_EX_STYLE(0x0200_0000 | 0x00040000 | 0x00010000); // COMPOSITED | APPWINDOW | CONTROLPARENT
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
        let (desired_w, desired_h) = clamped_settings_size(work.right - work.left, work.bottom - work.top, scale);
        let client_w = (desired_w as f32 * scale).round() as i32;
        let client_h = (desired_h as f32 * scale).round() as i32;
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

        // 仅保留输入控件为原生 EDIT（去边框，外壳完全由画布绘制）。
        let edit_style = WS_CHILD | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
        for id in EDIT_IDS {
            if let Ok(edit) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                windows::core::w!("EDIT"),
                PCWSTR::null(),
                edit_style,
                0,
                0,
                10,
                10,
                Some(hwnd),
                Some(HMENU(id as usize as *mut c_void)),
                Some(HINSTANCE(module.0)),
                None,
            ) {
                SendMessageW(edit, EM_SETMARGINS, Some(WPARAM(EC_LEFTMARGIN | EC_RIGHTMARGIN)), Some(LPARAM(0)));
                SendMessageW(edit, EM_SETMARGINS, Some(WPARAM(1)), Some(LPARAM(0)));
                SendMessageW(edit, EM_SETMARGINS, Some(WPARAM(1 << 16)), Some(LPARAM(0)));
                SendMessageW(edit, WM_SETFONT, Some(WPARAM(res.font_body.0 as usize)), Some(LPARAM(0)));
            }
        }
        let _ = SendMessageW(hwnd, DM_SETDEFID, Some(WPARAM(ID_SAVE as usize)), Some(LPARAM(0)));
        let mics = audio::microphones();
        let mut mic_ids = vec![String::new()];
        let mut mic_names = vec!["系统默认麦克风".to_string()];
        for device in &mics {
            mic_ids.push(device.id.clone());
            mic_names.push(device.name.clone());
        }
        let mic_idx = mic_ids.iter().position(|id| *id == current.mic_device).unwrap_or(0);
        let draft = DraftState::from_settings(current, mic_idx);
        let target_thumb = target_thumb_for(current.target, current.last_target);
        let monitor = crate::targets::mouse_monitor()
            .or_else(|_| crate::targets::monitor_by_index(0))
            .ok();
        let (source_w, source_h, source_hz) = match monitor {
            Some(m) => (
                (m.rect.right - m.rect.left).max(2) as u32,
                (m.rect.bottom - m.rect.top).max(2) as u32,
                m.refresh_hz,
            ),
            None => (1920, 1080, 60),
        };

        let toggle_anims = toggle_anims_from_draft(&draft);
        if let Ok(mut guard) = UI.lock() {
            *guard = Some(UiState {
                hwnd,
                current: current.clone(),
                draft,
                mic_ids,
                mic_names,
                page: 0,
                scale,
                logical_w: desired_w,
                logical_h: desired_h,
                res,
                hover: None,
                pressed: None,
                open_dropdown: None,
                dropdown_highlight: 0,
                focus_edit: None,
                capture_slot: None,
                last_brand_click: None,
                dirty: false,
                suppress_change: true,
                target_thumb,
                save_anim: 0.0,
                egg_anim: 0.0,
                nav_y_anim: nav_rect(0).y as f32,
                toggle_anims,
                dropdown_anim: 0.0,
                last_anim_tick: std::time::Instant::now(),
                brand_armed: false,
                source_w,
                source_h,
                source_hz,
            });
        }
        populate_edits(hwnd, current);
        if let Ok(mut guard) = UI.lock() {
            if let Some(st) = guard.as_mut() {
                st.suppress_change = false;
                st.dirty = false;
            }
        }
        sync_edit_controls(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetTimer(Some(hwnd), TIMER_TARGET_THUMB, THUMB_REFRESH_MS, None);
        let _ = UpdateWindow(hwnd);
        activate_window(hwnd);
    }
}

unsafe fn set_edit_text(hwnd: HWND, id: i32, text: &str) {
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

unsafe fn populate_edits(hwnd: HWND, settings: &Settings) {
    // 先把所有文本和抑制标志取出来并放锁，再写控件。
    // SetWindowTextW 会同步触发 EN_CHANGE -> settings_proc -> on_edit_changed 再次 UI.lock()，
    // 持锁写文本会自锁，窗口创建后卡在这里无法 ShowWindow。
    let (texts, previous) = {
        let Ok(mut g) = UI.lock() else { return };
        let Some(st) = g.as_mut() else { return };
        let previous = st.suppress_change;
        st.suppress_change = true;
        let texts = (
            settings.output_dir.to_string_lossy().to_string(),
            st.draft.custom_w.to_string(),
            st.draft.custom_h.to_string(),
            st.draft.custom_bitrate.to_string(),
            st.draft.countdown_secs.to_string(),
        );
        (texts, previous)
    };
    set_edit_text(hwnd, ID_DIR_EDIT, &texts.0);
    set_edit_text(hwnd, ID_CUSTOM_W, &texts.1);
    set_edit_text(hwnd, ID_CUSTOM_H, &texts.2);
    set_edit_text(hwnd, ID_CUSTOM_BITRATE, &texts.3);
    set_edit_text(hwnd, ID_COUNTDOWN_EDIT, &texts.4);
    if let Ok(mut g) = UI.lock() {
        if let Some(st) = g.as_mut() {
            st.suppress_change = previous;
        }
    }
}
// ---------------------------------------------------------------------------
// 文本/选项辅助
// ---------------------------------------------------------------------------

fn key_conflict_text(draft: &DraftState, current: &Settings) -> String {
    conflict_message(draft, current, &mut |combo| unsafe {
        let ok = RegisterHotKey(None, HOTKEY_PROBE_ID, HOT_KEY_MODIFIERS(combo.modifiers), combo.key).is_ok();
        if ok {
            let _ = UnregisterHotKey(None, HOTKEY_PROBE_ID);
        }
        ok
    })
}

fn conflict_message<F>(draft: &DraftState, current: &Settings, probe: &mut F) -> String
where
    F: FnMut(&KeyCombo) -> bool,
{
    let start = KeyCombo::new(draft.start_mods | recframe_core::settings::MOD_NOREPEAT, draft.start_key);
    let pause = KeyCombo::new(draft.pause_mods | recframe_core::settings::MOD_NOREPEAT, draft.pause_key);
    if start == pause {
        return format!("冲突：开始/结束与暂停/继续不能同为 {}", start.describe());
    }
    for combo in [start, pause] {
        if combo == current.start_stop || combo == current.pause_resume {
            continue;
        }
        if !probe(&combo) {
            return format!("冲突：{} 已被系统或其他程序占用", combo.describe());
        }
    }
    String::new()
}

#[allow(dead_code)]
fn dropdown_value(st: &UiState, id: i32) -> String {
    let d = &st.draft;
    match id {
        ID_FPS => {
            if d.fps_idx < FPS_CHOICES.len() {
                format!("{} FPS", FPS_CHOICES[d.fps_idx])
            } else {
                "跟随显示器刷新率".to_string()
            }
        }
        ID_RESOLUTION => {
            if d.res_idx == 0 {
                "原生分辨率".to_string()
            } else if d.res_idx > 0 && (d.res_idx as usize) <= RESOLUTION_CHOICES.len() {
                format!("{}p", RESOLUTION_CHOICES[(d.res_idx - 1) as usize])
            } else {
                "自定义（上限）".to_string()
            }
        }
        ID_CODEC => d.codec.describe().to_string(),
        ID_BITRATE => {
            if d.bitrate_idx <= 0 {
                "智能画质（推荐）".to_string()
            } else if (d.bitrate_idx as usize) <= BITRATE_CHOICES.len() {
                format!("{} Mbps", BITRATE_CHOICES[(d.bitrate_idx - 1) as usize])
            } else {
                "自定义".to_string()
            }
        }
        ID_MIC_DEVICE => st.mic_names.get(d.mic_idx).cloned().unwrap_or_else(|| "系统默认麦克风".to_string()),
        ID_TARGET_MOUSE => d.target.describe().to_string(),
        ID_HOLD_STOP => hold_stop_label(d.hold_stop_ms),
        ID_BORDER_WIDTH => match d.border_width {
            BorderWidth::Thin => "细（2 像素）",
            BorderWidth::Normal => "标准（3.5 像素）",
            BorderWidth::Thick => "粗（6 像素）",
        }
        .to_string(),
        ID_SOUND_STYLE => d.sound_style.describe().to_string(),
        _ => String::new(),
    }
}

fn dropdown_options(st: &UiState, id: i32) -> Vec<String> {
    match id {
        ID_FPS => {
            let mut v: Vec<String> = FPS_CHOICES.iter().map(|f| format!("{f} FPS")).collect();
            v.push("跟随显示器刷新率".to_string());
            v
        }
        ID_RESOLUTION => {
            let mut v = vec!["原生分辨率".to_string()];
            v.extend(RESOLUTION_CHOICES.iter().map(|h| format!("{h}p")));
            v.push("自定义（上限）".to_string());
            v
        }
        ID_CODEC => vec![VideoCodec::H264.describe().to_string(), VideoCodec::Hevc.describe().to_string()],
        ID_BITRATE => {
            let mut v = vec!["智能画质（推荐）".to_string()];
            v.extend(BITRATE_CHOICES.iter().map(|m| format!("{m} Mbps")));
            v.push("自定义".to_string());
            v
        }
        ID_MIC_DEVICE => st.mic_names.clone(),
        ID_TARGET_MOUSE => vec![
            TargetMode::Mouse.describe().to_string(),
            TargetMode::Ask.describe().to_string(),
            TargetMode::Last.describe().to_string(),
        ],
        ID_HOLD_STOP => recframe_core::settings::HOLD_STOP_CHOICES
            .iter()
            .map(|ms| hold_stop_label(*ms))
            .collect(),
        ID_BORDER_WIDTH => vec!["细（2 像素）".to_string(), "标准（3.5 像素）".to_string(), "粗（6 像素）".to_string()],
        ID_SOUND_STYLE => SoundStyle::all().iter().map(|s| s.describe().to_string()).collect(),
        _ => Vec::new(),
    }
}

fn selected_dropdown_index(st: &UiState, id: i32) -> usize {
    let d = &st.draft;
    match id {
        ID_FPS => d.fps_idx.min(FPS_CHOICES.len()),
        ID_RESOLUTION => d.res_idx.clamp(0, RESOLUTION_CHOICES.len() as i32 + 1) as usize,
        ID_CODEC => if d.codec == VideoCodec::Hevc { 1 } else { 0 },
        ID_BITRATE => d.bitrate_idx.clamp(0, BITRATE_CHOICES.len() as i32 + 1) as usize,
        ID_MIC_DEVICE => d.mic_idx,
        ID_TARGET_MOUSE => match d.target {
            TargetMode::Mouse => 0,
            TargetMode::Ask => 1,
            TargetMode::Last => 2,
        },
        ID_HOLD_STOP => recframe_core::settings::HOLD_STOP_CHOICES
            .iter()
            .position(|v| *v == d.hold_stop_ms)
            .unwrap_or(0),
        ID_BORDER_WIDTH => match d.border_width {
            BorderWidth::Thin => 0,
            BorderWidth::Normal => 1,
            BorderWidth::Thick => 2,
        },
        ID_SOUND_STYLE => SoundStyle::all().iter().position(|s| *s == d.sound_style).unwrap_or(0),
        _ => 0,
    }
}

fn edit_specs(st: &UiState) -> Vec<(i32, Frame, bool)> {
    let w = st.logical_w;
    let mut out = Vec::new();
    if st.open_dropdown.is_some() {
        return out;
    }
    match st.page {
        0 => out.push((ID_DIR_EDIT, edit_inner(page0_dir_field()), true)),
        1 => {
            out.push((ID_COUNTDOWN_EDIT, edit_inner(page1_countdown_edit()), st.draft.countdown_on));
        }
        2 => {
            let custom_res = st.draft.resolution_custom();
            out.push((ID_CUSTOM_W, edit_inner(page2_custom_w()), custom_res));
            out.push((ID_CUSTOM_H, edit_inner(page2_custom_h()), custom_res));
            if st.draft.bitrate_custom() {
                out.push((ID_CUSTOM_BITRATE, edit_inner(page2_bitrate_edit()), true));
            }
        }
        _ => {}
    }
    let _ = w;
    out
}

unsafe fn sync_edit_controls(hwnd: HWND) {
    let (specs, scale, focused) = {
        let Ok(guard) = UI.lock() else { return };
        let Some(st) = guard.as_ref() else { return };
        (edit_specs(st), st.scale, st.focus_edit)
    };
    let visible_ids: Vec<i32> = specs.iter().map(|(id, _, _)| *id).collect();
    for id in EDIT_IDS {
        let Ok(ctrl) = GetDlgItem(Some(hwnd), id) else { continue };
        if let Some((_, frame, enabled)) = specs.iter().find(|(eid, _, _)| *eid == id) {
            let x = (frame.x as f32 * scale).round() as i32;
            let y = (frame.y as f32 * scale).round() as i32;
            let w = (frame.w as f32 * scale).round() as i32;
            let h = (frame.h as f32 * scale).round() as i32;
            let _ = SetWindowPos(ctrl, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            let _ = ShowWindow(ctrl, SW_SHOW);
            if IsWindowEnabled(ctrl).as_bool() != *enabled {
                let _ = EnableWindow(ctrl, *enabled);
            }
            let _ = RedrawWindow(Some(ctrl), None, None, RDW_INVALIDATE | RDW_UPDATENOW);
        } else {
            let _ = ShowWindow(ctrl, SW_HIDE);
        }
    }
    if let Some(fid) = focused {
        if !visible_ids.contains(&fid) {
            let _ = SetFocus(Some(hwnd));
        }
    }
}

// ---------------------------------------------------------------------------
// 绘制：图元进画布，文字用 GDI 叠在画布上
// ---------------------------------------------------------------------------

fn px(v: i32, s: f32) -> f32 {
    v as f32 * s
}

fn fill_round(sf: &mut Surface, f: Frame, radius: i32, color: (u8, u8, u8), alpha: f32, s: f32) {
    sf.fill_round_rect(px(f.x, s), px(f.y, s), px(f.w, s), px(f.h, s), radius as f32 * s, color, alpha);
}

fn stroke_round(sf: &mut Surface, f: Frame, radius: i32, thickness: f32, color: (u8, u8, u8), alpha: f32, s: f32) {
    let x = px(f.x, s) + 0.5;
    let y = px(f.y, s) + 0.5;
    let w = (px(f.w, s) - 1.0).max(1.0);
    let h = (px(f.h, s) - 1.0).max(1.0);
    sf.stroke_round_rect(x, y, w, h, radius as f32 * s, (thickness * s).max(1.0), color, alpha);
}

fn card_shape(sf: &mut Surface, f: Frame, s: f32) {
    fill_round(sf, f, 12, ui::CARD, 1.0, s);
    stroke_round(sf, f, 12, 1.0, ui::BORDER, 1.0, s);
}

fn divider_shape(sf: &mut Surface, x: i32, y: i32, w: i32, s: f32) {
    sf.fill_rect(px(x, s), px(y, s), px(w, s), (1.0 * s).max(1.0), ui::DIVIDER, 1.0);
}

fn field_shape(sf: &mut Surface, f: Frame, focused: bool, enabled: bool, s: f32) {
    let bg = if enabled { ui::INPUT } else { ui::INPUT_DISABLED };
    let border = if focused && enabled { ui::ACCENT } else if enabled { ui::BORDER_STRONG } else { ui::BORDER };
    let thickness = if focused && enabled { 1.5 } else { 1.0 };
    fill_round(sf, f, 8, bg, 1.0, s);
    stroke_round(sf, f, 8, thickness, border, 1.0, s);
}

fn dd_arrow_shape(sf: &mut Surface, f: Frame, enabled: bool, s: f32) {
    let ax = (f.right() - 14) as f32 * s;
    let ay = (f.y + f.h / 2) as f32 * s;
    let color = if enabled { ui::INK_SUB } else { ui::INK_DISABLED };
    sf.stroke_segment(ax - 3.4 * s, ay - 1.6 * s, ax, ay + 1.6 * s, 1.4 * s, color, 1.0);
    sf.stroke_segment(ax, ay + 1.6 * s, ax + 3.4 * s, ay - 1.6 * s, 1.4 * s, color, 1.0);
}

fn secondary_button_shape(sf: &mut Surface, f: Frame, hovered: bool, pressed: bool, enabled: bool, s: f32) {
    let bg = if !enabled {
        ui::INPUT_DISABLED
    } else if pressed {
        ui::SELECTED_BG
    } else if hovered {
        ui::CARD_ALT
    } else {
        ui::INPUT
    };
    fill_round(sf, f, 8, bg, 1.0, s);
    stroke_round(sf, f, 8, 1.0, ui::BORDER_STRONG, 1.0, s);
}

fn primary_button_shape(sf: &mut Surface, f: Frame, hovered: bool, pressed: bool, alpha: f32, s: f32) {
    let bg = if pressed {
        ui::PRIMARY_PRESSED
    } else if hovered {
        ui::PRIMARY_HOVER
    } else {
        ui::PRIMARY_BG
    };
    fill_round(sf, f, 8, bg, alpha.clamp(0.0, 1.0), s);
}

fn toggle_shape(
    sf: &mut Surface,
    right: i32,
    row_y: i32,
    row_h: i32,
    checked: bool,
    hovered: bool,
    enabled: bool,
    anim: f32,
    s: f32,
) {
    let track_w = 38;
    let track_h = 22;
    let tx = right - track_w;
    let ty = row_y + (row_h - track_h) / 2;
    let t = if enabled { anim.clamp(0.0, 1.0) } else if checked { 1.0 } else { 0.0 };
    let on = if hovered { ui::ACCENT_DEEP } else { ui::ACCENT };
    let color = if enabled {
        lerp_rgb(ui::TOGGLE_OFF, on, t)
    } else if checked {
        ui::TOGGLE_OFF
    } else {
        ui::INPUT_DISABLED
    };
    fill_round(sf, Frame::new(tx, ty, track_w, track_h), 11, color, 1.0, s);
    let knob_r = 8.0;
    let kx_off = tx as f32 + 3.0 + knob_r;
    let kx_on = tx as f32 + track_w as f32 - 3.0 - knob_r;
    let kx = kx_off + (kx_on - kx_off) * t;
    let ky = ty as f32 + track_h as f32 * 0.5;
    sf.fill_circle((kx - 0.4) * s, (ky + 0.7) * s, (knob_r + 0.4) * s, ui::INK_SUB, 0.16);
    sf.fill_circle(kx * s, ky * s, knob_r * s, if enabled { ui::INPUT } else { ui::INPUT_DISABLED }, 1.0);
}

fn minimize_button_shape(sf: &mut Surface, f: Frame, hovered: bool, pressed: bool, s: f32) {
    if pressed || hovered {
        fill_round(sf, f, 8, if pressed { ui::SELECTED_BG } else { ui::HOVER }, 1.0, s);
    }
    let cx = f.x as f32 + f.w as f32 * 0.5;
    let cy = f.y as f32 + f.h as f32 * 0.5;
    let arm = 5.4f32;
    let color = if hovered || pressed { ui::INK } else { ui::INK_MUTED };
    let t = (1.6 * s).max(1.5);
    sf.stroke_segment((cx - arm) * s, cy * s, (cx + arm) * s, cy * s, t, color, 1.0);
}

fn close_button_shape(sf: &mut Surface, f: Frame, hovered: bool, pressed: bool, s: f32) {
    if pressed || hovered {
        fill_round(sf, f, 8, if pressed { ui::ACCENT_SOFT } else { ui::HOVER }, 1.0, s);
    }
    let cx = f.x as f32 + f.w as f32 * 0.5;
    let cy = f.y as f32 + f.h as f32 * 0.5;
    let arm = 5.2f32;
    let color = if hovered || pressed { ui::ACCENT_DEEP } else { ui::INK_MUTED };
    let t = (1.6 * s).max(1.5);
    sf.stroke_segment((cx - arm) * s, (cy - arm) * s, (cx + arm) * s, (cy + arm) * s, t, color, 1.0);
    sf.stroke_segment((cx + arm) * s, (cy - arm) * s, (cx - arm) * s, (cy + arm) * s, t, color, 1.0);
}

fn draw_nav_icon(sf: &mut ui::Surface, index: usize, f: Frame, s: f32, color: (u8, u8, u8), alpha: f32) {
    // 16x16 逻辑网格，全部用矢量几何绘制，125%/150% 缩放下不会像位图那样发糊。
    let ox = f.x as f32 + 11.0;
    let oy = f.y as f32 + (f.h as f32 - 16.0) * 0.5;
    let p = |x: f32, y: f32| -> (f32, f32) { ((ox + x) * s, (oy + y) * s) };
    let seg = |sf: &mut ui::Surface, x0: f32, y0: f32, x1: f32, y1: f32, th: f32| {
        let (ax, ay) = p(x0, y0);
        let (bx, by) = p(x1, y1);
        sf.stroke_segment(ax, ay, bx, by, th * s, color, alpha);
    };
    let dot = |sf: &mut ui::Surface, cx: f32, cy: f32, r: f32| {
        let (px, py) = p(cx, cy);
        sf.fill_circle(px, py, r * s, color, alpha);
    };
    match index {
        0 => {
            // 常规：三行滑杆
            for (y, knob) in [(4.0_f32, 5.2_f32), (8.0, 10.8), (12.0, 6.4)] {
                seg(sf, 1.5, y, knob - 2.6, y, 1.55);
                seg(sf, knob + 2.6, y, 14.5, y, 1.55);
                dot(sf, knob, y, 1.9);
            }
        }
        1 => {
            // 快捷键：小键盘轮廓 + 按键点
            let (x, y) = p(1.2, 2.6);
            sf.stroke_round_rect(x, y, 13.6 * s, 10.8 * s, 2.4 * s, 1.55 * s, color, alpha);
            for (kx, ky) in [(4.3, 5.8), (7.4, 5.8), (10.5, 5.8), (5.2, 9.6), (10.9, 9.6)] {
                dot(sf, kx, ky, 1.0);
            }
            seg(sf, 6.8, 9.6, 9.3, 9.6, 1.55);
        }
        2 => {
            // 画面：播放三角
            let (x, y) = p(1.6, 2.6);
            sf.stroke_round_rect(x, y, 12.8 * s, 10.8 * s, 2.3 * s, 1.55 * s, color, alpha);
            seg(sf, 6.2, 5.3, 6.2, 10.7, 1.55);
            seg(sf, 6.2, 5.3, 10.9, 8.0, 1.55);
            seg(sf, 10.9, 8.0, 6.2, 10.7, 1.55);
        }
        _ => {
            // 声音与取景：四角取景框 + 中心点
            seg(sf, 2.0, 6.2, 2.0, 2.2, 1.55);
            seg(sf, 2.0, 2.2, 6.2, 2.2, 1.55);
            seg(sf, 9.8, 2.2, 14.0, 2.2, 1.55);
            seg(sf, 14.0, 2.2, 14.0, 6.2, 1.55);
            seg(sf, 14.0, 9.8, 14.0, 13.8, 1.55);
            seg(sf, 14.0, 13.8, 9.8, 13.8, 1.55);
            seg(sf, 6.2, 13.8, 2.0, 13.8, 1.55);
            seg(sf, 2.0, 13.8, 2.0, 9.8, 1.55);
            dot(sf, 8.0, 8.0, 1.5);
        }
    }
}
fn draw_brand_pixels(sf: &mut Surface, ix: i32, iy: i32, size: i32) {
    let mut cache = BRAND_CACHE.lock().unwrap();
    let expected = (size.max(0) * size.max(0)) as usize;
    if cache.0 != size || cache.1.len() != expected {
        let brand = ui::render_brand_pixels(size, ui::ACCENT, false);
        *cache = (size, brand.pixels);
    }
    let brand = &cache.1;
    for py in 0..size {
        for pxx in 0..size {
            let p = brand[(py * size + pxx) as usize];
            let a = ((p >> 24) & 0xFF) as f32 / 255.0;
            if a > 0.002 {
                let color = (((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8);
                sf.blend_opaque(ix + pxx, iy + py, color, a);
            }
        }
    }
}

fn preview_scene_shape(sf: &mut Surface, area: Frame, draft: &DraftState, s: f32) {
    fill_round(sf, area, 10, (24, 27, 34), 1.0, s);
    let inner_x = area.x + 16;
    let inner_y = area.y + 18;
    fill_round(sf, Frame::new(inner_x, inner_y, 78, 48), 5, (38, 43, 54), 1.0, s);
    sf.fill_round_rect(px(inner_x + 10, s), px(inner_y + 12, s), px(38, s), 4.0 * s, 2.0 * s, (104, 112, 130), 0.9);
    sf.fill_round_rect(px(inner_x + 10, s), px(inner_y + 23, s), px(52, s), 3.0 * s, 1.5 * s, (70, 77, 93), 0.9);
    sf.fill_round_rect(px(inner_x + 10, s), px(inner_y + 32, s), px(34, s), 3.0 * s, 1.5 * s, (70, 77, 93), 0.9);
    let bar_x = area.x + 118;
    let bar_y = area.y + 24;
    fill_round(sf, Frame::new(bar_x, bar_y, area.w - 134, 4), 2, (64, 71, 87), 1.0, s);
    fill_round(sf, Frame::new(bar_x, bar_y + 13, area.w - 160, 4), 2, (50, 56, 70), 1.0, s);
    fill_round(sf, Frame::new(bar_x, bar_y + 26, area.w - 146, 4), 2, (50, 56, 70), 1.0, s);

    if draft.show_border {
        let red = (232, 36, 44);
        let bx = px(area.x, s);
        let by = px(area.y, s);
        let bw = px(area.w, s);
        let bh = px(area.h, s);
        let t = border_preview_px(draft.border_width, s);
        sf.fill_rect(bx, by, bw, t, red, 0.96);
        sf.fill_rect(bx, by + bh - t, bw, t, red, 0.96);
        sf.fill_rect(bx, by, t, bh, red, 0.96);
        sf.fill_rect(bx + bw - t, by, t, bh, red, 0.96);

        let pill_w = 46;
        let pill_h = 14;
        let pf = Frame::new(area.x + area.w - pill_w - 10, area.y + 9, pill_w, pill_h);
        fill_round(sf, pf, 7, (14, 16, 20), 0.92, s);
        sf.fill_circle(px(pf.x + 8, s), px(pf.y + 7, s), 2.2 * s, red, 1.0);
        fill_round(sf, Frame::new(pf.x + 14, pf.y + 5, 12, 3), 1, (240, 242, 247), 0.9, s);
        fill_round(sf, Frame::new(pf.x + 29, pf.y + 5, 11, 3), 1, (170, 176, 190), 0.85, s);
    }
}

fn text_rect(f: Frame, s: f32) -> RECT {
    RECT {
        left: (f.x as f32 * s).round() as i32,
        top: (f.y as f32 * s).round() as i32,
        right: (f.right() as f32 * s).round() as i32,
        bottom: (f.bottom() as f32 * s).round() as i32,
    }
}

fn draw_label(canvas: &DibCanvas, font: HFONT, text: &str, f: Frame, color: (u8, u8, u8), s: f32) {
    canvas.draw_text(font, text, text_rect(f, s), color, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
}

fn draw_centered(canvas: &DibCanvas, font: HFONT, text: &str, f: Frame, color: (u8, u8, u8), s: f32) {
    canvas.draw_text(font, text, text_rect(f, s), color, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
}

fn draw_wrapped(canvas: &DibCanvas, font: HFONT, text: &str, f: Frame, color: (u8, u8, u8), s: f32) {
    canvas.draw_text(font, text, text_rect(f, s), color, DT_LEFT | DT_TOP | DT_WORDBREAK);
}

#[derive(Clone, Default)]
struct PreviewFields {
    dir: String,
    custom_w: String,
    custom_h: String,
    custom_bitrate: String,
    countdown: String,
}

struct View<'a> {
    page: usize,
    hover: Option<Action>,
    pressed: Option<Action>,
    open_dropdown: Option<i32>,
    #[allow(dead_code)]
    dropdown_highlight: usize,
    capture_slot: Option<i32>,
    focus_edit: Option<i32>,
    #[allow(dead_code)]
    dirty: bool,
    save_anim: f32,
    egg_anim: f32,
    nav_y_anim: f32,
    toggle_anims: [f32; 14],
    #[allow(dead_code)]
    dropdown_anim: f32,
    source_w: u32,
    source_h: u32,
    source_hz: u32,
    mic_names: &'a [String],
    preview: Option<&'a PreviewFields>,
    target_thumb: Option<&'a crate::targets::Thumb>,
}

fn paint_settings_ui(canvas: &mut DibCanvas, draft: &DraftState, res: &Resources, scale: f32, view: &View<'_>) {
    let s = scale.max(1.0);
    let lw = (canvas.surface.width as f32 / s).round() as i32;
    let lh = (canvas.surface.height as f32 / s).round() as i32;
    let right = content_right(lw) - PAD_R;
    let cw = content_right(lw) - CONTENT_X;
    let page = view.page;
    {
        let sf = &mut canvas.surface;
        sf.fill(ui::CANVAS);
        sf.fill_rect(0.0, 0.0, px(168, s), px(lh, s), ui::SIDEBAR, 1.0);
        sf.fill_rect(px(167, s), 0.0, (1.0 * s).max(1.0), px(lh, s), ui::DIVIDER, 1.0);

        // 侧栏品牌图标（品牌朱红）：图标与 RECFrame 文字垂直居中对齐。
        let icon_x = (18.0 * s).round() as i32;
        let icon_y = (22.0 * s).round() as i32;
        draw_brand_pixels(sf, icon_x, icon_y, (28.0 * s).round().max(16.0) as i32);
        if view.egg_anim > 0.002 {
            fill_round(sf, brand_rect(), 10, ui::ACCENT, 0.12 * view.egg_anim, s);
            sf.fill_circle(
                px(icon_x + 24, s),
                px(icon_y + 4, s),
                2.5 * s,
                ui::ACCENT,
                view.egg_anim,
            );
        }

        // 共享元素侧栏选中指示器：随 nav_y_anim 平滑滑动，支持连点中途反向。
        let active_nav = nav_rect(page);
        let ind_y = view.nav_y_anim;
        sf.fill_round_rect(
            px(active_nav.x, s),
            ind_y * s,
            px(active_nav.w, s),
            px(active_nav.h, s),
            8.0 * s,
            ui::SELECTED_BG,
            1.0,
        );
        sf.fill_round_rect(
            px(active_nav.x + 3, s),
            (ind_y + 8.0) * s,
            px(3, s),
            px(active_nav.h - 16, s),
            1.0 * s,
            ui::ACCENT,
            1.0,
        );

        for i in 0..4 {
            let f = nav_rect(i);
            let active = page == i;
            let hovered = view.hover == Some(Action::Nav(i));
            let pressed = view.pressed == Some(Action::Nav(i));
            if !active {
                if pressed {
                    fill_round(sf, f, 8, ui::SELECTED_BG, 0.72, s);
                } else if hovered {
                    fill_round(sf, f, 8, ui::HOVER, 1.0, s);
                }
            }
            draw_nav_icon(sf, i, f, s, if active { ui::ACCENT } else { ui::ACCENT_DEEP }, if active { 1.0 } else { 0.78 });
        }

        // 底部保存按钮：按 save_anim 丝滑交叉过渡「已保存」↔「保存更改」。
        let save_a = ease_out_cubic(view.save_anim);
        let base = save_rect(lh);
        if save_a < 0.99 {
            fill_round(sf, base, 8, ui::HOVER, 0.9 * (1.0 - save_a), s);
            stroke_round(sf, base, 8, 1.0, ui::BORDER, 1.0 - save_a, s);
        }
        if save_a > 0.01 {
            let sv = Frame::new(
                base.x,
                base.y + ((1.0 - save_a) * 4.0).round() as i32,
                base.w,
                base.h,
            );
            primary_button_shape(
                sf,
                sv,
                view.hover == Some(Action::Save),
                view.pressed == Some(Action::Save),
                save_a,
                s,
            );
        }

        minimize_button_shape(
            sf,
            minimize_rect(lw),
            view.hover == Some(Action::Minimize),
            view.pressed == Some(Action::Minimize),
            s,
        );
        close_button_shape(
            sf,
            close_rect(lw),
            view.hover == Some(Action::Close),
            view.pressed == Some(Action::Close),
            s,
        );

        match page {
            0 => {
                card_shape(sf, Frame::new(CONTENT_X, 76, cw, 52), s);
                field_shape(sf, page0_dir_field(), view.focus_edit == Some(ID_DIR_EDIT), true, s);
                secondary_button_shape(
                    sf,
                    page0_browse_rect(),
                    view.hover == Some(Action::Browse),
                    view.pressed == Some(Action::Browse),
                    true,
                    s,
                );

                let ta = |id: i32| toggle_index(id).map(|i| view.toggle_anims[i]).unwrap_or_else(|| if toggle_checked(draft, id) { 1.0 } else { 0.0 });
                card_shape(sf, Frame::new(CONTENT_X, 152, cw, 88), s);
                divider_shape(sf, CONTENT_X + PAD_R, 196, cw - PAD_R * 2, s);
                toggle_shape(sf, right, 152, ROW_H, draft.autostart, view.hover == Some(Action::Toggle(ID_AUTOSTART)), true, ta(ID_AUTOSTART), s);
                secondary_button_shape(
                    sf,
                    small_button_before_toggle(right, 196, 84),
                    view.hover == Some(Action::CheckUpdate),
                    view.pressed == Some(Action::CheckUpdate),
                    true,
                    s,
                );
                toggle_shape(sf, right, 196, ROW_H, draft.auto_update, view.hover == Some(Action::Toggle(ID_AUTO_UPDATE)), true, ta(ID_AUTO_UPDATE), s);

                card_shape(sf, Frame::new(CONTENT_X, 264, cw, 176), s);
                for y in [308, 352, 396] {
                    divider_shape(sf, CONTENT_X + PAD_R, y, cw - PAD_R * 2, s);
                }
                toggle_shape(sf, right, 264, ROW_H, draft.trim_memory, view.hover == Some(Action::Toggle(ID_TRIM)), true, ta(ID_TRIM), s);
                secondary_button_shape(
                    sf,
                    small_button_before_toggle(right, 308, 84),
                    view.hover == Some(Action::CleanCache),
                    view.pressed == Some(Action::CleanCache),
                    true,
                    s,
                );
                toggle_shape(sf, right, 308, ROW_H, draft.auto_clean_cache, view.hover == Some(Action::Toggle(ID_AUTO_CLEAN)), true, ta(ID_AUTO_CLEAN), s);
                toggle_shape(sf, right, 352, ROW_H, draft.copy_path, view.hover == Some(Action::Toggle(ID_COPY_PATH)), true, ta(ID_COPY_PATH), s);
                toggle_shape(sf, right, 396, ROW_H, draft.notify_saved, view.hover == Some(Action::Toggle(ID_NOTIFY_SAVED)), true, ta(ID_NOTIFY_SAVED), s);
            }
            1 => {
                let ta = |id: i32| toggle_index(id).map(|i| view.toggle_anims[i]).unwrap_or_else(|| if toggle_checked(draft, id) { 1.0 } else { 0.0 });
                card_shape(sf, Frame::new(CONTENT_X, 76, cw, 88), s);
                divider_shape(sf, CONTENT_X + PAD_R, 120, cw - PAD_R * 2, s);
                for row_y in [76, 120] {
                    let cap = if row_y == 76 { ID_CAPTURE_START } else { ID_CAPTURE_PAUSE };
                    let active = view.capture_slot == Some(cap) || view.hover == Some(Action::KeyCapture(cap));
                    secondary_button_shape(sf, page1_key_rect(row_y), active, false, true, s);
                }
                card_shape(sf, Frame::new(CONTENT_X, 200, cw, 88), s);
                divider_shape(sf, CONTENT_X + PAD_R, 244, cw - PAD_R * 2, s);
                toggle_shape(sf, right, 200, ROW_H, draft.countdown_on, view.hover == Some(Action::Toggle(ID_COUNTDOWN)), true, ta(ID_COUNTDOWN), s);
                field_shape(sf, page1_countdown_edit(), view.focus_edit == Some(ID_COUNTDOWN_EDIT), draft.countdown_on, s);
                field_shape(sf, page1_hold_dropdown(lw), view.open_dropdown == Some(ID_HOLD_STOP), true, s);
                dd_arrow_shape(sf, page1_hold_dropdown(lw), true, s);
            }
            2 => {
                let ta = |id: i32| toggle_index(id).map(|i| view.toggle_anims[i]).unwrap_or_else(|| if toggle_checked(draft, id) { 1.0 } else { 0.0 });
                card_shape(sf, Frame::new(CONTENT_X, 76, cw, 170), s);
                field_shape(sf, page2_target_dropdown(lw), view.open_dropdown == Some(ID_TARGET_MOUSE), true, s);
                dd_arrow_shape(sf, page2_target_dropdown(lw), true, s);
                let pv = page2_thumb_outer();
                fill_round(sf, pv, 6, ui::CARD_ALT, 1.0, s);
                stroke_round(sf, pv, 6, 1.0, ui::BORDER, 1.0, s);

                card_shape(sf, Frame::new(CONTENT_X, 260, cw, 232), s);
                for i in 1..=5 {
                    divider_shape(sf, CONTENT_X + PAD_R, 260 + i * 36, cw - PAD_R * 2, s);
                }
                field_shape(sf, page2_fps_dropdown(lw), view.open_dropdown == Some(ID_FPS), true, s);
                dd_arrow_shape(sf, page2_fps_dropdown(lw), true, s);
                field_shape(sf, page2_res_dropdown(lw), view.open_dropdown == Some(ID_RESOLUTION), true, s);
                dd_arrow_shape(sf, page2_res_dropdown(lw), true, s);
                let custom_res = draft.resolution_custom();
                field_shape(sf, page2_custom_w(), view.focus_edit == Some(ID_CUSTOM_W), custom_res, s);
                field_shape(sf, page2_custom_h(), view.focus_edit == Some(ID_CUSTOM_H), custom_res, s);
                field_shape(sf, page2_codec_dropdown(lw), view.open_dropdown == Some(ID_CODEC), true, s);
                dd_arrow_shape(sf, page2_codec_dropdown(lw), true, s);
                field_shape(sf, page2_bitrate_dropdown(lw), view.open_dropdown == Some(ID_BITRATE), true, s);
                dd_arrow_shape(sf, page2_bitrate_dropdown(lw), true, s);
                if draft.bitrate_custom() {
                    field_shape(sf, page2_bitrate_edit(), view.focus_edit == Some(ID_CUSTOM_BITRATE), true, s);
                }
                toggle_shape(sf, right, page2_row_y(5), PAGE2_CURSOR_ROW_H, draft.record_cursor, view.hover == Some(Action::Toggle(ID_RECORD_CURSOR)), true, ta(ID_RECORD_CURSOR), s);
            }
            _ => {
                let ta = |id: i32| toggle_index(id).map(|i| view.toggle_anims[i]).unwrap_or_else(|| if toggle_checked(draft, id) { 1.0 } else { 0.0 });
                card_shape(sf, Frame::new(CONTENT_X, 76, 300, 230), s);
                preview_scene_shape(sf, Frame::new(204, 92, 272, 153), draft, s);
                divider_shape(sf, 204, 255, 272, s);
                field_shape(sf, page3_border_dropdown(), view.open_dropdown == Some(ID_BORDER_WIDTH), true, s);
                dd_arrow_shape(sf, page3_border_dropdown(), true, s);

                let rx = 502;
                let r_right = rx + 256 - PAD_R;
                card_shape(sf, Frame::new(rx, 76, 256, 230), s);
                for i in 1..=3 {
                    let y = page3_toggle_row(i);
                    divider_shape(sf, rx + PAD_R, y, 256 - PAD_R * 2, s);
                }
                let t = |id: i32| view.hover == Some(Action::Toggle(id));
                for (row, id) in [
                    (page3_toggle_row(0), ID_SHOW_BORDER),
                    (page3_toggle_row(1), ID_RECORD_BORDER),
                    (page3_toggle_row(2), ID_RECORD_BAR),
                    (page3_toggle_row(3), ID_SOUND_EFFECTS),
                ] {
                    let checked = toggle_checked(draft, id);
                    let enabled = !toggle_disabled(draft, id);
                    toggle_shape(sf, r_right, row, page3_toggle_h(), checked, t(id), enabled, ta(id), s);
                }

                card_shape(sf, Frame::new(CONTENT_X, 318, cw, 56), s);
                field_shape(sf, page3_sound_dropdown(lw), view.open_dropdown == Some(ID_SOUND_STYLE), true, s);
                dd_arrow_shape(sf, page3_sound_dropdown(lw), true, s);

                card_shape(sf, Frame::new(CONTENT_X, PAGE3_AUDIO_CARD_Y, cw, 148), s);
                divider_shape(sf, CONTENT_X + PAD_R, PAGE3_MIC_ROW_Y, cw - PAD_R * 2, s);
                divider_shape(sf, CONTENT_X + PAD_R, 474, cw - PAD_R * 2, s);
                toggle_shape(sf, right, PAGE3_AUDIO_CARD_Y, ROW_H, draft.record_system_audio, view.hover == Some(Action::Toggle(ID_SOUND_SYSTEM)), true, ta(ID_SOUND_SYSTEM), s);
                toggle_shape(sf, right, PAGE3_MIC_ROW_Y, ROW_H, draft.record_microphone, view.hover == Some(Action::Toggle(ID_MIC)), true, ta(ID_MIC), s);
                field_shape(sf, page3_mic_dropdown(lw), view.open_dropdown == Some(ID_MIC_DEVICE), draft.record_microphone, s);
                dd_arrow_shape(sf, page3_mic_dropdown(lw), draft.record_microphone, s);
            }
        }
    }

    // 画布最外圈补 1px 描边，确保浅色设置窗在白色背景上轮廓清晰。
    {
        let sf = &mut canvas.surface;
        let sw = sf.width as f32;
        let sh = sf.height as f32;
        sf.stroke_round_rect(0.5, 0.5, sw - 1.0, sh - 1.0, 0.0, 1.0, ui::BORDER_STRONG, 0.85);
    }
    canvas.flush_pixels();

    if page == 2 {
        let outer = page2_thumb_outer();
        if let Some(thumb) = view.target_thumb {
            let inner = page2_thumb_inner();
            canvas.draw_bitmap(
                px(inner.x, s) as i32,
                px(inner.y, s) as i32,
                px(inner.w, s) as i32,
                px(inner.h, s) as i32,
                &thumb.pixels,
                thumb.w,
                thumb.h,
            );
        } else {
            draw_centered(canvas, res.font_sub, "暂无画面预览", outer, ui::INK_MUTED, s);
        }
    }

    let close = minimize_rect(lw);
    let title = match page {
        0 => "常规",
        1 => "快捷键与计时",
        2 => "画面",
        _ => "声音与取景",
    };
    draw_label(canvas, res.font_title, title, Frame::new(CONTENT_X, 12, close.x - CONTENT_X - 12, 28), ui::INK, s);

    // 侧栏文字：只保留 RECFrame，不再重复写“录屏软件”。
    draw_label(canvas, res.font_brand, "RECFrame", Frame::new(54, 22, 106, 30), ui::INK, s);
    let nav_names = ["常规", "快捷键与计时", "画面", "声音与取景"];
    for i in 0..4 {
        let f = nav_rect(i);
        let active = page == i;
        let color = if active { ui::INK } else { ui::INK_MUTED };
        draw_label(
            canvas,
            if active { res.font_nav_active } else { res.font_btn },
            nav_names[i],
            Frame::new(f.x + 33, f.y, f.w - 36, f.h),
            color,
            s,
        );
    }
    let save_a = ease_out_cubic(view.save_anim);
    if save_a >= 0.5 {
        let base = save_rect(lh);
        let sv = Frame::new(base.x, base.y + ((1.0 - save_a) * 4.0).round() as i32, base.w, base.h);
        draw_centered(canvas, res.font_btn, "保存更改", sv, ui::PRIMARY_TEXT, s);
    } else {
        draw_centered(canvas, res.font_sub, "已保存", save_rect(lh), ui::INK_SUB, s);
    }
    draw_centered(
        canvas,
        res.font_sub,
        &format!("v{}", env!("CARGO_PKG_VERSION")),
        Frame::new(4, lh - 27, 160, 15),
        ui::INK_SUB,
        s,
    );

    match page {
        0 => {
            draw_label(canvas, res.font_body, "保存目录", Frame::new(CONTENT_X + PAD_R, 88, 96, 28), ui::INK, s);
            if let Some(p) = view.preview {
                draw_label(canvas, res.font_body, &p.dir, Frame::new(318, 92, 274, 20), ui::INK, s);
            }
            draw_centered(canvas, res.font_btn, "浏览…", page0_browse_rect(), ui::INK, s);

            draw_label(canvas, res.font_body, "开机自动启动", Frame::new(CONTENT_X + PAD_R, 152, 330, ROW_H), ui::INK, s);
            draw_label(canvas, res.font_body, "自动安装普通更新", Frame::new(CONTENT_X + PAD_R, 196, 300, ROW_H), ui::INK, s);
            let checking = crate::tray::update_check_in_progress();
            draw_centered(
                canvas,
                res.font_btn,
                if checking { "检查中…" } else { "检查更新" },
                small_button_before_toggle(right, 196, 84),
                if checking { ui::INK_SUB } else { ui::INK },
                s,
            );

            draw_label(canvas, res.font_body, "录制后自动释放闲置内存", Frame::new(CONTENT_X + PAD_R, 264, 350, ROW_H), ui::INK, s);
            draw_label(canvas, res.font_body, "录制后自动清理临时缓存", Frame::new(CONTENT_X + PAD_R, 308, 320, ROW_H), ui::INK, s);
            draw_centered(canvas, res.font_btn, "清理缓存", small_button_before_toggle(right, 308, 84), ui::INK, s);
            draw_label(canvas, res.font_body, "录完把视频复制到剪贴板", Frame::new(CONTENT_X + PAD_R, 352, 350, ROW_H), ui::INK, s);
            draw_label(canvas, res.font_body, "保存后弹出 Windows 通知", Frame::new(CONTENT_X + PAD_R, 396, 350, ROW_H), ui::INK, s);
        }
        1 => {

            draw_label(canvas, res.font_body, "开始 / 结束", Frame::new(CONTENT_X + PAD_R, 76, 190, ROW_H), ui::INK, s);
            draw_label(canvas, res.font_body, "暂停 / 继续", Frame::new(CONTENT_X + PAD_R, 120, 190, ROW_H), ui::INK, s);
            let key_rows = [
                (76, ID_CAPTURE_START, draft.start_mods, draft.start_key),
                (120, ID_CAPTURE_PAUSE, draft.pause_mods, draft.pause_key),
            ];
            for (row_y, cap_id, mods, key) in key_rows {
                let capturing = view.capture_slot == Some(cap_id);
                let combo = KeyCombo::new(mods, key);
                let label = if capturing { "按下按键…".to_string() } else { combo.describe() };
                draw_centered(
                    canvas,
                    res.font_btn,
                    &label,
                    page1_key_rect(row_y),
                    if capturing { ui::ACCENT_DEEP } else { ui::INK },
                    s,
                );
            }
            if !draft.key_hint.is_empty() {
                let color = if draft.key_hint.starts_with("冲突") || draft.key_hint.starts_with("快捷键") {
                    ui::ACCENT_DEEP
                } else {
                    ui::INK_SUB
                };
                draw_wrapped(
                    canvas,
                    res.font_sub,
                    &draft.key_hint,
                    Frame::new(CONTENT_X + PAD_R, 166, cw - PAD_R * 2, 32),
                    color,
                    s,
                );
            }
            draw_label(canvas, res.font_body, "开始前倒计时", Frame::new(CONTENT_X + PAD_R, 200, 260, ROW_H), ui::INK, s);
            let cd_color = if draft.countdown_on { ui::INK } else { ui::INK_DISABLED };
            if let Some(p) = view.preview {
                draw_label(canvas, res.font_body, &p.countdown, Frame::new(564, 208, 36, 28), cd_color, s);
            }
            draw_label(canvas, res.font_sub, "秒", Frame::new(608, 208, 18, 28), cd_color, s);
            draw_label(canvas, res.font_body, "停止键长按确认", Frame::new(CONTENT_X + PAD_R, 244, 260, ROW_H), ui::INK, s);
        }
        2 => {
            draw_label(canvas, res.font_body, "录制目标", Frame::new(CONTENT_X + PAD_R, 88, 180, 28), ui::INK, s);
            let preview_text = match draft.target {
                TargetMode::Mouse => "实时预览 · 当前显示器",
                TargetMode::Ask => "实时预览 · 光标所在屏幕",
                TargetMode::Last => {
                    if draft.last_target_text.contains("没有记录") {
                        "实时预览 · 尚无上次目标"
                    } else {
                        "实时预览 · 沿用上次选择"
                    }
                }
            };
            draw_label(canvas, res.font_body, preview_text, Frame::new(416, 130, right - 416, 28), ui::INK, s);
            draw_label(
                canvas,
                res.font_sub,
                &draft.last_target_text,
                Frame::new(416, 162, right - 416, 22),
                ui::INK_SUB,
                s,
            );
            draw_label(canvas, res.font_body, "帧率", Frame::new(CONTENT_X + PAD_R, page2_row_y(0), 200, 38), ui::INK, s);
            draw_label(canvas, res.font_body, "分辨率", Frame::new(CONTENT_X + PAD_R, page2_row_y(1), 200, 38), ui::INK, s);
            let res_on = draft.resolution_custom();
            draw_label(
                canvas,
                res.font_body,
                "自定义上限",
                Frame::new(CONTENT_X + PAD_R, page2_row_y(2), 220, 38),
                if res_on { ui::INK } else { ui::INK_DISABLED },
                s,
            );
            draw_centered(
                canvas,
                res.font_body,
                "×",
                Frame::new(604, page2_row_y(2) + 5, 18, 28),
                if res_on { ui::INK_MUTED } else { ui::INK_DISABLED },
                s,
            );
            if let Some(p) = view.preview {
                let c = if res_on { ui::INK } else { ui::INK_DISABLED };
                draw_label(canvas, res.font_body, &p.custom_w, Frame::new(548, page2_row_y(2) + 9, 50, 20), c, s);
                draw_label(canvas, res.font_body, &p.custom_h, Frame::new(628, page2_row_y(2) + 9, 50, 20), c, s);
            }
            draw_label(canvas, res.font_body, "视频编码", Frame::new(CONTENT_X + PAD_R, page2_row_y(3), 200, 38), ui::INK, s);
            draw_label(canvas, res.font_body, "视频码率", Frame::new(CONTENT_X + PAD_R, page2_row_y(4), 200, 38), ui::INK, s);
            draw_label(
                canvas,
                res.font_sub,
                &volume_hint_for(draft, view.source_w, view.source_h, view.source_hz),
                Frame::new(292, page2_row_y(4), 136, 38),
                ui::INK_SUB,
                s,
            );
            if draft.bitrate_custom() {
                draw_label(canvas, res.font_sub, "Mbps", Frame::new(484, page2_row_y(4) + 5, 44, 28), ui::INK_MUTED, s);
                if let Some(p) = view.preview {
                    draw_label(canvas, res.font_body, &p.custom_bitrate, Frame::new(438, page2_row_y(4) + 9, 40, 20), ui::INK, s);
                }
            }
            draw_label(canvas, res.font_body, "录制鼠标光标", Frame::new(CONTENT_X + PAD_R, page2_row_y(5), 320, 44), ui::INK, s);
        }
        _ => {
            draw_label(canvas, res.font_body, "取景红框粗细", Frame::new(204, 263, 96, 28), ui::INK, s);
            let row_label = |i: i32| Frame::new(516, page3_toggle_row(i) + 4, 168, ROW_H);
            let dis_border = toggle_disabled(draft, ID_RECORD_BORDER);
            let dis_bar = toggle_disabled(draft, ID_RECORD_BAR);
            draw_label(canvas, res.font_body, "显示取景红框与时间码", row_label(0), ui::INK, s);
            draw_label(
                canvas,
                res.font_body,
                "将取景边框录入成片",
                row_label(1),
                if dis_border { ui::INK_DISABLED } else { ui::INK },
                s,
            );
            draw_label(
                canvas,
                res.font_body,
                "将时间码录入成片",
                row_label(2),
                if dis_bar { ui::INK_DISABLED } else { ui::INK },
                s,
            );
            draw_label(canvas, res.font_body, "播放录制提示音", row_label(3), ui::INK, s);
            draw_label(canvas, res.font_body, "提示音风格", Frame::new(CONTENT_X + PAD_R, 332, 240, 28), ui::INK, s);
            draw_label(canvas, res.font_body, "录制系统声音", Frame::new(CONTENT_X + PAD_R, 386, 360, ROW_H), ui::INK, s);
            draw_label(canvas, res.font_body, "录制麦克风", Frame::new(CONTENT_X + PAD_R, 430, 320, ROW_H), ui::INK, s);
            draw_label(
                canvas,
                res.font_body,
                "麦克风设备",
                Frame::new(CONTENT_X + PAD_R, 474, 280, ROW_H),
                if draft.record_microphone { ui::INK } else { ui::INK_DISABLED },
                s,
            );
        }
    }

    // 下拉值文字
    let dd_ids: &[i32] = match page {
        1 => &[ID_HOLD_STOP],
        2 => &[ID_TARGET_MOUSE, ID_FPS, ID_RESOLUTION, ID_CODEC, ID_BITRATE],
        3 => &[ID_BORDER_WIDTH, ID_SOUND_STYLE, ID_MIC_DEVICE],
        _ => &[],
    };
    for &id in dd_ids {
        if let Some(f) = dropdown_rect(page, id, lw) {
            let enabled = match id {
                ID_MIC_DEVICE => draft.record_microphone,
                _ => true,
            };
            let value = dropdown_value_for(id, draft, view.mic_names);
            canvas.draw_text(
                res.font_body,
                &value,
                text_rect(Frame::new(f.x + 10, f.y, f.w - 28, f.h), s),
                if enabled { ui::INK } else { ui::INK_DISABLED },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }
    }
}

fn dropdown_value_for(id: i32, draft: &DraftState, mic_names: &[String]) -> String {
    match id {
        ID_FPS => {
            if draft.fps_idx < FPS_CHOICES.len() {
                format!("{} FPS", FPS_CHOICES[draft.fps_idx])
            } else {
                "跟随显示器刷新率".to_string()
            }
        }
        ID_RESOLUTION => {
            if draft.res_idx == 0 {
                "原生分辨率".to_string()
            } else if draft.res_idx > 0 && (draft.res_idx as usize) <= RESOLUTION_CHOICES.len() {
                format!("{}p", RESOLUTION_CHOICES[(draft.res_idx - 1) as usize])
            } else {
                "自定义（上限）".to_string()
            }
        }
        ID_CODEC => draft.codec.describe().to_string(),
        ID_BITRATE => {
            if draft.bitrate_idx <= 0 {
                "智能画质（推荐）".to_string()
            } else if (draft.bitrate_idx as usize) <= BITRATE_CHOICES.len() {
                format!("{} Mbps", BITRATE_CHOICES[(draft.bitrate_idx - 1) as usize])
            } else {
                "自定义".to_string()
            }
        }
        ID_MIC_DEVICE => mic_names.get(draft.mic_idx).cloned().unwrap_or_else(|| "系统默认麦克风".to_string()),
        ID_TARGET_MOUSE => draft.target.describe().to_string(),
        ID_HOLD_STOP => hold_stop_label(draft.hold_stop_ms),
        ID_BORDER_WIDTH => match draft.border_width {
            BorderWidth::Thin => "细（2 像素）",
            BorderWidth::Normal => "标准（3.5 像素）",
            BorderWidth::Thick => "粗（6 像素）",
        }
        .to_string(),
        ID_SOUND_STYLE => draft.sound_style.describe().to_string(),
        _ => String::new(),
    }
}

fn popup_list_rect(field: Frame, count: usize, lw: i32, lh: i32) -> Frame {
    let item_h = 30;
    let pad = 6;
    let list_w = field.w.max(160).min(lw - 20);
    let list_h = count as i32 * item_h + pad * 2;
    let x = field.x.min(lw - 10 - list_w).max(CONTENT_X);
    let below = field.bottom() + 4;
    let y = if below + list_h <= lh - 8 {
        below
    } else {
        (field.y - 4 - list_h).max(8)
    };
    Frame::new(x, y, list_w, list_h)
}

fn popup_item_rect(list: Frame, index: usize) -> Frame {
    Frame::new(list.x + 4, list.y + 6 + index as i32 * 30, list.w - 8, 30)
}

fn dropdown_geometry(st: &UiState, id: i32) -> Option<(Frame, Frame)> {
    let field = dropdown_rect(st.page, id, st.logical_w)?;
    let count = dropdown_options(st, id).len();
    if count == 0 {
        return None;
    }
    Some((field, popup_list_rect(field, count, st.logical_w, st.logical_h)))
}

fn draw_dropdown_popup(
    canvas: &mut DibCanvas,
    st: &UiState,
    page: usize,
    id: i32,
    highlight: usize,
    anim: f32,
    s: f32,
) {
    let Some(field) = dropdown_rect(page, id, st.logical_w) else { return };
    let options = dropdown_options(st, id);
    if options.is_empty() {
        return;
    }
    let a = ease_out_cubic(anim.clamp(0.0, 1.0));
    if a <= 0.01 {
        return;
    }
    let base = popup_list_rect(field, options.len(), st.logical_w, st.logical_h);
    let dy = -((1.0 - a) * 4.0).round() as i32;
    let list = Frame::new(base.x, base.y + dy, base.w, base.h);
    canvas.read_back_pixels();
    {
        let sf = &mut canvas.surface;
        fill_round(sf, Frame::new(list.x + 2, list.y + 4, list.w, list.h), 12, (20, 20, 19), 0.10 * a, s);
        fill_round(sf, Frame::new(list.x + 1, list.y + 7, list.w, list.h), 12, (20, 20, 19), 0.06 * a, s);
        fill_round(sf, list, 12, ui::INPUT, a, s);
        stroke_round(sf, list, 12, 1.0, ui::BORDER_STRONG, a, s);
        let selected = selected_dropdown_index(st, id);
        for i in 0..options.len() {
            if i == highlight || i == selected {
                let item = popup_item_rect(list, i);
                fill_round(
                    sf,
                    Frame::new(item.x, item.y + 2, item.w, item.h - 4),
                    6,
                    if i == selected { ui::ACCENT_SOFT } else { ui::HOVER },
                    a,
                    s,
                );
            }
        }
    }
    canvas.flush_pixels();
    if a > 0.15 {
        let selected = selected_dropdown_index(st, id);
        for (i, text) in options.iter().enumerate() {
            let item = popup_item_rect(list, i);
            canvas.draw_text(
                st.res.font_body,
                text,
                text_rect(Frame::new(item.x + 6, item.y, item.w - 12, item.h), s),
                if i == selected { ui::ACCENT_DEEP } else { ui::INK },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 交互
// ---------------------------------------------------------------------------

unsafe fn invalidate(hwnd: HWND) {
    // 不强制 UpdateWindow：同步全窗重绘会和定时器/弹窗消息打架，造成可感知白帧或卡顿。
    let _ = InvalidateRect(Some(hwnd), None, false);
}

unsafe fn refresh_after_change(hwnd: HWND) {
    {
        if let Ok(mut g) = UI.lock() {
            if let Some(st) = g.as_mut() {
                let current = st.current.clone();
                st.draft.update_hints(&current);
            }
        }
    }
    refresh_dirty(hwnd);
    sync_edit_controls(hwnd);
    invalidate(hwnd);
}

/// 按目标模式抓预览：当前显示器优先，抓取失败时回退到上次保存的目标。
fn target_thumb_for(
    target: TargetMode,
    last: Option<recframe_core::settings::SavedTarget>,
) -> Option<crate::targets::Thumb> {
    let saved = || last.and_then(crate::targets::capture_saved_thumb);
    match target {
        TargetMode::Last => saved(),
        TargetMode::Mouse | TargetMode::Ask => {
            crate::targets::capture_cursor_monitor_thumb().or_else(saved)
        }
    }
}

unsafe fn refresh_dirty(hwnd: HWND) {
    let new_dirty = is_dirty(hwnd);
    if let Ok(mut g) = UI.lock() {
        if let Some(st) = g.as_mut() {
            st.dirty = new_dirty;
            let reduced = reduce_motion();
            st.save_anim = settle_save_anim(new_dirty, reduced, st.save_anim);
            if !reduced {
                let _ = SetTimer(Some(hwnd), TIMER_UI_ANIM, 16, None);
            }
        }
    }
}

unsafe fn invalidate_anim(hwnd: HWND, logical_h: i32, scale: f32) {
    let s = scale.max(1.0);
    let save = save_rect(logical_h);
    let brand = brand_rect();
    let sr = RECT {
        left: ((save.x - 2) as f32 * s).floor() as i32,
        top: ((save.y - 8) as f32 * s).floor() as i32,
        right: ((save.right() + 2) as f32 * s).ceil() as i32,
        bottom: ((save.bottom() + 4) as f32 * s).ceil() as i32,
    };
    let br = RECT {
        left: ((brand.x - 2) as f32 * s).floor() as i32,
        top: ((brand.y - 2) as f32 * s).floor() as i32,
        right: ((brand.right() + 2) as f32 * s).ceil() as i32,
        bottom: ((brand.bottom() + 2) as f32 * s).ceil() as i32,
    };
    let _ = InvalidateRect(Some(hwnd), Some(&sr as *const RECT), false);
    let _ = InvalidateRect(Some(hwnd), Some(&br as *const RECT), false);
    let _ = UpdateWindow(hwnd);
}

unsafe fn start_ui_anim(hwnd: HWND) {
    let reduced = reduce_motion();
    if let Ok(mut g) = UI.lock() {
        if let Some(st) = g.as_mut() {
            st.last_anim_tick = std::time::Instant::now();
            if reduced {
                st.save_anim = if st.dirty { 1.0 } else { 0.0 };
                st.nav_y_anim = nav_rect(st.page).y as f32;
                st.toggle_anims = toggle_anims_from_draft(&st.draft);
                st.dropdown_anim = if st.open_dropdown.is_some() { 1.0 } else { 0.0 };
                st.egg_anim = 0.0;
                return;
            }
        }
    }
    if !reduced {
        let _ = SetTimer(Some(hwnd), TIMER_UI_ANIM, 16, None);
    }
}

unsafe fn anim_step(hwnd: HWND) {
    let mut settled = true;
    let mut need_full = false;
    let mut redraw = None;
    if let Ok(mut g) = UI.lock() {
        if let Some(st) = g.as_mut() {
            let now = std::time::Instant::now();
            let dt_s = now.saturating_duration_since(st.last_anim_tick).as_secs_f32().clamp(0.004, 0.04);
            st.last_anim_tick = now;

            let target = if st.dirty { 1.0 } else { 0.0 };
            let step = 16.0 / SAVE_ANIM_MS;
            if (st.save_anim - target).abs() > 0.002 {
                st.save_anim = move_toward(st.save_anim, target, step);
                settled = false;
            } else {
                st.save_anim = target;
            }
            if st.egg_anim > 0.002 {
                st.egg_anim = move_toward(st.egg_anim, 0.0, 16.0 / EGG_ANIM_MS);
                settled = false;
            } else {
                st.egg_anim = 0.0;
            }

            let nav_target = nav_rect(st.page).y as f32;
            if (st.nav_y_anim - nav_target).abs() > 0.2 {
                st.nav_y_anim = damp(st.nav_y_anim, nav_target, 24.0, dt_s);
                settled = false;
                need_full = true;
            } else {
                st.nav_y_anim = nav_target;
            }

            for (i, &id) in TOGGLE_IDS.iter().enumerate() {
                let t = if toggle_checked(&st.draft, id) { 1.0 } else { 0.0 };
                if (st.toggle_anims[i] - t).abs() > 0.004 {
                    st.toggle_anims[i] = damp(st.toggle_anims[i], t, 26.0, dt_s);
                    settled = false;
                    need_full = true;
                } else {
                    st.toggle_anims[i] = t;
                }
            }

            let dd_target = if st.open_dropdown.is_some() { 1.0 } else { 0.0 };
            if (st.dropdown_anim - dd_target).abs() > 0.004 {
                st.dropdown_anim = damp(st.dropdown_anim, dd_target, 28.0, dt_s);
                settled = false;
                need_full = true;
            } else {
                st.dropdown_anim = dd_target;
            }

            if !settled {
                redraw = Some((st.logical_h, st.scale));
            }
        }
    }
    // 必须先在锁外释放 UI，再触发重绘：WM_PAINT 会再次获取 UI 锁，同线程重入会死锁。
    if let Some((logical_h, scale)) = redraw {
        if need_full {
            let _ = InvalidateRect(Some(hwnd), None, false);
        } else {
            invalidate_anim(hwnd, logical_h, scale);
        }
    }
    if settled {
        let _ = KillTimer(Some(hwnd), TIMER_UI_ANIM);
    }
}

unsafe fn close(hwnd: HWND) {
    let _ = DestroyWindow(hwnd);
}

unsafe fn open_site(hwnd: HWND) {
    let url = wide(SITE_URL);
    let result = ShellExecuteW(
        Some(hwnd),
        windows::core::w!("open"),
        PCWSTR(url.as_ptr()),
        PCWSTR::null(),
        PCWSTR::null(),
        SW_SHOWNORMAL,
    );
    if (result.0 as isize) <= 32 {
        log::error("打开官网失败");
    }
}

unsafe fn handle_action(hwnd: HWND, action: Action) {
    match action {
        Action::Minimize => {
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        }
        Action::Close => confirm_close(hwnd),
        Action::Brand => {
            let mut open = false;
            if let Ok(mut g) = UI.lock() {
                if let Some(st) = g.as_mut() {
                    if st.brand_armed {
                        st.brand_armed = false;
                        let _ = KillTimer(Some(hwnd), TIMER_BRAND_CLICK);
                        open = true;
                    } else {
                        st.brand_armed = true;
                        st.last_brand_click = Some(std::time::Instant::now());
                        let _ = SetTimer(Some(hwnd), TIMER_BRAND_CLICK, GetDoubleClickTime(), None);
                    }
                }
            }
            if open {
                open_site(hwnd);
            }
        }
        Action::Nav(idx) => switch_page(hwnd, idx),
        Action::Save => {
            if is_dirty(hwnd) {
                save(hwnd);
            }
        }
        Action::Dropdown(id) => {
            let (highlight, count) = {
                let Ok(g) = UI.lock() else { return };
                let Some(st) = g.as_ref() else { return };
                (selected_dropdown_index(st, id), dropdown_options(st, id).len())
            };
            if count == 0 {
                return;
            }
            if let Ok(mut g) = UI.lock() {
                if let Some(st) = g.as_mut() {
                    st.open_dropdown = Some(id);
                    st.dropdown_highlight = highlight;
                    st.dropdown_anim = 0.0;
                }
            }
            sync_edit_controls(hwnd);
            start_ui_anim(hwnd);
            invalidate(hwnd);
        }
        Action::Toggle(id) => {
            let changed = if let Ok(mut g) = UI.lock() {
                g.as_mut().map(|st| toggle_draft(&mut st.draft, id)).unwrap_or(false)
            } else {
                false
            };
            if changed {
                start_ui_anim(hwnd);
                refresh_after_change(hwnd);
            }
        }
        Action::Edit(id) => {
            if id != 0 {
                if let Ok(ctrl) = GetDlgItem(Some(hwnd), id) {
                    if IsWindowEnabled(ctrl).as_bool() {
                        let _ = SetFocus(Some(ctrl));
                    }
                }
            }
        }
        Action::KeyCapture(slot) => {
            if let Ok(mut g) = UI.lock() {
                if let Some(st) = g.as_mut() {
                    st.capture_slot = Some(slot);
                }
            }
            let _ = SetFocus(Some(hwnd));
            invalidate(hwnd);
        }
        Action::Browse => {
            browse(hwnd);
            refresh_after_change(hwnd);
        }
        Action::CleanCache => clean_cache_now(hwnd),
        Action::CheckUpdate => {
            crate::tray::manual_update_check();
            invalidate(hwnd);
        }
    }
}

unsafe fn select_dropdown(hwnd: HWND, id: i32, index: usize) {
    let mut sound_cue: Option<SoundStyle> = None;
    if let Ok(mut g) = UI.lock() {
        if let Some(st) = g.as_mut() {
            let d = &mut st.draft;
            match id {
                ID_FPS => d.fps_idx = index.min(FPS_CHOICES.len()),
                ID_RESOLUTION => d.res_idx = index.min(RESOLUTION_CHOICES.len() + 1) as i32,
                ID_CODEC => d.codec = if index == 1 { VideoCodec::Hevc } else { VideoCodec::H264 },
                ID_BITRATE => d.bitrate_idx = index.min(BITRATE_CHOICES.len() + 1) as i32,
                ID_MIC_DEVICE => d.mic_idx = index.min(st.mic_names.len().saturating_sub(1)),
                ID_TARGET_MOUSE => {
                    st.draft.target = match index {
                        0 => TargetMode::Mouse,
                        1 => TargetMode::Ask,
                        _ => TargetMode::Last,
                    };
                    let next = target_thumb_for(st.draft.target, st.current.last_target);
                    if next.is_some()
                        || (st.draft.target == TargetMode::Last && st.current.last_target.is_none())
                    {
                        st.target_thumb = next;
                    }
                }
                ID_HOLD_STOP => {
                    if let Some(ms) = recframe_core::settings::HOLD_STOP_CHOICES.get(index).copied() {
                        d.hold_stop_ms = ms;
                    }
                }
                ID_BORDER_WIDTH => {
                    d.border_width = match index {
                        0 => BorderWidth::Thin,
                        1 => BorderWidth::Normal,
                        _ => BorderWidth::Thick,
                    }
                }
                ID_SOUND_STYLE => {
                    let styles = SoundStyle::all();
                    if let Some(style) = styles.get(index).copied() {
                        d.sound_style = style;
                        if d.sound_effects {
                            sound_cue = Some(style);
                        }
                    }
                }
                _ => {}
            }
            st.open_dropdown = None;
            st.dropdown_anim = 0.0;
            st.hover = None;
            st.pressed = None;
        }
    }
    if let Some(style) = sound_cue {
        sound::play_async_style(Cue::Start, style);
    }
    refresh_after_change(hwnd);
    let _ = SetFocus(Some(hwnd));
}

unsafe fn close_dropdown(hwnd: HWND) {
    if let Ok(mut g) = UI.lock() {
        if let Some(st) = g.as_mut() {
            st.open_dropdown = None;
            st.dropdown_anim = 0.0;
        }
    }
    sync_edit_controls(hwnd);
    invalidate(hwnd);
}

unsafe fn switch_page(hwnd: HWND, new_page: usize) {
    if new_page > 3 {
        return;
    }
    let changed = if let Ok(mut g) = UI.lock() {
        if let Some(st) = g.as_mut() {
            if st.page == new_page {
                false
            } else {
                st.page = new_page;
                st.open_dropdown = None;
                st.dropdown_anim = 0.0;
                st.capture_slot = None;
                st.hover = None;
                st.pressed = None;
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
    sync_edit_controls(hwnd);
    let _ = SetFocus(Some(hwnd));
    start_ui_anim(hwnd);
    invalidate(hwnd);
}

unsafe fn browse(hwnd: HWND) {
    let result: windows::core::Result<IFileOpenDialog> =
        CoCreateInstance(&FileOpenDialog, None::<&windows::core::IUnknown>, CLSCTX_ALL);
    let Ok(dialog) = result else { return };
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
                    set_edit_text(hwnd, ID_DIR_EDIT, &text);
                }
                CoTaskMemFree(Some(name.0 as *const c_void));
            }
        }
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
    collect_with_checks(hwnd, current, true)
}

unsafe fn collect_for_dirty(hwnd: HWND, current: &Settings) -> Result<Settings, String> {
    collect_with_checks(hwnd, current, false)
}

unsafe fn collect_with_checks(hwnd: HWND, current: &Settings, verify: bool) -> Result<Settings, String> {
    let output_dir_text = get_text(hwnd, ID_DIR_EDIT);
    if output_dir_text.is_empty() {
        return Err("保存目录不能为空。".to_string());
    }
    let output_dir = std::path::PathBuf::from(output_dir_text);
    if verify {
        if let Err(err) = recorder::probe_writable(&output_dir) {
            return Err(format!("保存目录不可写：{err}"));
        }
    }
    let draft = UI
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.draft.clone()))
        .ok_or_else(|| "窗口状态不可用。".to_string())?;

    let start_stop = KeyCombo::new(draft.start_mods | recframe_core::settings::MOD_NOREPEAT, draft.start_key);
    let pause_resume = KeyCombo::new(draft.pause_mods | recframe_core::settings::MOD_NOREPEAT, draft.pause_key);
    if start_stop == pause_resume {
        return Err(format!("开始/结束和暂停/继续不能是同一个组合（{}）。", start_stop.describe()));
    }
    if start_stop.key == 0 || pause_resume.key == 0 {
        return Err("快捷键还没按下：请点击按钮后按一个键。".to_string());
    }
    if verify {
        let conflict = UI
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|st| key_conflict_text(&st.draft, &st.current)));
        if let Some(msg) = conflict {
            if !msg.is_empty() {
                return Err(format!("保存被拒绝：{msg}"));
            }
        }
    }

    let countdown_seconds = if draft.countdown_on {
        let secs = get_text(hwnd, ID_COUNTDOWN_EDIT)
            .parse::<u32>()
            .map_err(|_| "倒计时要填 1 到 60 之间的整数秒。".to_string())?;
        if !(1..=60).contains(&secs) {
            return Err("倒计时要在 1 到 60 秒之间。".to_string());
        }
        secs
    } else {
        0
    };

    let fps = draft.fps_mode();
    let resolution = if draft.resolution_custom() {
        let w = get_text(hwnd, ID_CUSTOM_W)
            .parse::<u32>()
            .map_err(|_| "自定义宽度要填 320 到 16384 的整数。".to_string())?;
        let h = get_text(hwnd, ID_CUSTOM_H)
            .parse::<u32>()
            .map_err(|_| "自定义高度要填 240 到 16384 的整数。".to_string())?;
        if !(320..=16384).contains(&w) || !(240..=16384).contains(&h) {
            return Err("自定义宽高要在 320×240 到 16384×16384 之间。".to_string());
        }
        ResolutionMode::Custom { max_width: w, max_height: h }
    } else {
        draft.resolution_mode()
    };
    let bitrate = if draft.bitrate_custom() {
        let mbps = get_text(hwnd, ID_CUSTOM_BITRATE)
            .parse::<u32>()
            .map_err(|_| "自定义码率要填 1 到 200 之间的整数（Mbps）。".to_string())?;
        if !(1..=200).contains(&mbps) {
            return Err("自定义码率要在 1 到 200 Mbps 之间。".to_string());
        }
        BitrateMode::FixedMbps(mbps)
    } else {
        draft.bitrate_mode()
    };

    let hold_stop_ms = draft.hold_stop_ms;

    let mic_device = UI
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().and_then(|s| s.mic_ids.get(s.draft.mic_idx).cloned()))
        .unwrap_or_default();

    let mut settings = Settings {
        output_dir,
        fps,
        resolution,
        codec: draft.codec,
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
        hold_stop_ms,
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

unsafe fn is_dirty(hwnd: HWND) -> bool {
    let Some(current) = UI.lock().ok().and_then(|g| g.as_ref().map(|s| s.current.clone())) else {
        return false;
    };
    match collect_for_dirty(hwnd, &current) {
        Ok(settings) => settings.serialize() != current.serialize(),
        Err(_) => true,
    }
}

unsafe fn save(hwnd: HWND) {
    let Some(current) = UI.lock().ok().and_then(|g| g.as_ref().map(|s| s.current.clone())) else {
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
        let actions = [ModalAction::new("取消", ModalRole::Secondary), ModalAction::new("保存", ModalRole::Primary)];
        let body = format!("保存目录改为\n{}？", settings.output_dir.display());
        let choice = modal::show(hwnd, "更改保存目录", &body, &actions, 1, 0);
        if choice != 1 {
            log::info("用户取消更改保存目录，设置未保存");
            return;
        }
    }
    match crate::tray::apply_ui_settings(settings.clone()) {
        Ok(()) => {
            crate::diagnostics::note_event("settings-saved", Some(&settings.output_dir));
            log::info("设置已保存并生效");
            // 保存后留在设置窗内，刷新基准状态回到「已保存」，方便继续调整其他项。
            if let Ok(mut g) = UI.lock() {
                if let Some(st) = g.as_mut() {
                    st.current = settings.clone();
                    st.draft.update_hints(&st.current);
                    st.dirty = false;
                    if reduce_motion() {
                        st.save_anim = 0.0;
                    }
                }
            }
            start_ui_anim(hwnd);
            invalidate(hwnd);
        }
        Err(message) => show_error(hwnd, "设置没有保存", &message),
    }
}

unsafe fn show_error(hwnd: HWND, title: &str, message: &str) {
    let actions = [ModalAction::new("知道了", ModalRole::Secondary)];
    let _ = modal::show(hwnd, title, message, &actions, 0, 0);
}

unsafe fn show_info(hwnd: HWND, title: &str, message: &str) {
    let actions = [ModalAction::new("知道了", ModalRole::Secondary)];
    let _ = modal::show(hwnd, title, message, &actions, 0, 0);
}

unsafe fn confirm_close(hwnd: HWND) {
    if !is_dirty(hwnd) {
        close(hwnd);
        return;
    }
    let actions = [
        ModalAction::new("不保存", ModalRole::Secondary),
        ModalAction::new("取消", ModalRole::Secondary),
        ModalAction::new("保存", ModalRole::Primary),
    ];
    let choice = modal::show(hwnd, "保存更改？", "你对设置做了改动，还没有保存。", &actions, 2, 1);
    if choice == 2 {
        save(hwnd);
    } else if choice == 0 {
        close(hwnd);
    }
}

// ---------------------------------------------------------------------------
// 键盘与点击事件
// ---------------------------------------------------------------------------

unsafe fn handle_dropdown_key(hwnd: HWND, vk: u16) -> bool {
    let (id, count, mut hi) = {
        let Ok(g) = UI.lock() else { return false };
        let Some(st) = g.as_ref() else { return false };
        let Some(id) = st.open_dropdown else { return false };
        (id, dropdown_options(st, id).len(), st.dropdown_highlight)
    };
    if count == 0 {
        return false;
    }
    match vk {
        v if v == VK_DOWN.0 => {
            hi = (hi + 1) % count;
            if let Ok(mut g) = UI.lock() {
                if let Some(st) = g.as_mut() {
                    st.dropdown_highlight = hi;
                }
            }
            invalidate(hwnd);
            true
        }
        v if v == VK_UP.0 => {
            hi = if hi == 0 { count - 1 } else { hi - 1 };
            if let Ok(mut g) = UI.lock() {
                if let Some(st) = g.as_mut() {
                    st.dropdown_highlight = hi;
                }
            }
            invalidate(hwnd);
            true
        }
        v if v == VK_RETURN.0 => {
            select_dropdown(hwnd, id, hi.min(count - 1));
            true
        }
        v if v == VK_ESCAPE.0 => {
            close_dropdown(hwnd);
            true
        }
        _ => false,
    }
}

unsafe fn on_lbutton_down(hwnd: HWND, lx: i32, ly: i32) {
    let (scale, open_popup) = {
        let Ok(g) = UI.lock() else { return };
        let Some(st) = g.as_ref() else { return };
        (st.scale, st.open_dropdown)
    };
    let x = lx as f32 / scale;
    let y = ly as f32 / scale;

    if let Some(id) = open_popup {
        let selected = {
            let Ok(g) = UI.lock() else { return };
            let Some(st) = g.as_ref() else { return };
            let geo = dropdown_geometry(st, id);
            geo.and_then(|(_, list)| {
                let count = dropdown_options(st, id).len();
                (0..count).find(|i| popup_item_rect(list, *i).contains(x, y))
            })
        };
        if let Some(idx) = selected {
            select_dropdown(hwnd, id, idx);
        } else {
            close_dropdown(hwnd);
        }
        return;
    }

    let action = {
        if let Ok(mut g) = UI.lock() {
            if let Some(st) = g.as_mut() {
                if st.capture_slot.is_some() {
                    st.capture_slot = None;
                    st.hover = None;
                }
            }
        }
        let Ok(g) = UI.lock() else { return };
        let Some(st) = g.as_ref() else { return };
        hit_test(st, x, y)
    };
    match action {
        Some(Action::Edit(id)) => {
            handle_action(hwnd, Action::Edit(id));
        }
        Some(action) => {
            let _ = SetFocus(Some(hwnd));
            if let Ok(mut g) = UI.lock() {
                if let Some(st) = g.as_mut() {
                    st.pressed = Some(action);
                    st.hover = Some(action);
                }
            }
            let _ = SetCapture(hwnd);
            invalidate(hwnd);
        }
        None => {
            if let Ok(mut g) = UI.lock() {
                if let Some(st) = g.as_mut() {
                    st.pressed = None;
                }
            }
            let _ = SetFocus(Some(hwnd));
            invalidate(hwnd);
        }
    }
}

unsafe fn on_lbutton_up(hwnd: HWND, lx: i32, ly: i32) {
    // 先取出 pressed 再 ReleaseCapture：ReleaseCapture 会同步发 WM_CAPTURECHANGED，
    // 若先释放捕获，WM_CAPTURECHANGED 会把 pressed 清掉，导致所有点击都失效。
    let fire = {
        let Ok(mut g) = UI.lock() else { return };
        let Some(st) = g.as_mut() else { return };
        let x = lx as f32 / st.scale;
        let y = ly as f32 / st.scale;
        let pressed = st.pressed.take();
        let over = hit_test(st, x, y);
        st.hover = over;
        match (pressed, over) {
            (Some(a), Some(b)) if a == b && !matches!(a, Action::Edit(_)) => Some(a),
            _ => None,
        }
    };
    if GetCapture() == hwnd {
        let _ = ReleaseCapture();
    }
    if let Some(action) = fire {
        handle_action(hwnd, action);
    }
    invalidate(hwnd);
}

unsafe fn handle_capture_key(hwnd: HWND, msg: u32, wparam: WPARAM) {
    let vk = wparam.0 as u32;
    let is_sys = msg == WM_SYSKEYDOWN;
    if vk == VK_ESCAPE.0 as u32 {
        if let Ok(mut g) = UI.lock() {
            if let Some(st) = g.as_mut() {
                st.capture_slot = None;
            }
        }
        invalidate(hwnd);
        return;
    }
    if is_sys && (vk == VK_RETURN.0 as u32 || vk == VK_TAB.0 as u32) {
        return;
    }
    let Some(key) = key_from_vk(vk) else { return };
    let mods = modifiers_now();
    // 捕获槽位独占键盘：普通字母/数字也允许保存为快捷键；纯修饰键已在 key_from_vk 过滤。
    let accepted = if let Ok(mut g) = UI.lock() {
        if let Some(st) = g.as_mut() {
            if let Some(slot) = st.capture_slot.take() {
                if slot == ID_CAPTURE_START {
                    st.draft.start_mods = mods;
                    st.draft.start_key = key;
                } else {
                    st.draft.pause_mods = mods;
                    st.draft.pause_key = key;
                }
                true
            } else {
                false
            }
        } else {
            false
        }
    } else {
        false
    };
    if accepted {
        refresh_after_change(hwnd);
    }
}

fn key_from_vk(vk: u32) -> Option<u32> {
    if matches!(vk as u16, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0x5D | 0xA0..=0xA5 | 0x5F | 0x25..=0x28) {
        return None;
    }
    Some(vk & 0xFF)
}

fn modifiers_now() -> u32 {
    unsafe {
        let mut m = 0u32;
        let down = |vk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| -> bool {
            (GetKeyState(vk.0 as i32) as u16 & 0x8000) != 0
        };
        if down(VK_CONTROL) {
            m |= MOD_CONTROL;
        }
        if down(VK_MENU) {
            m |= MOD_ALT;
        }
        if down(VK_SHIFT) {
            m |= MOD_SHIFT;
        }
        if down(VK_LWIN) || down(VK_RWIN) {
            m |= MOD_WIN;
        }
        m
    }
}

// ---------------------------------------------------------------------------
// 窗口过程
// ---------------------------------------------------------------------------

unsafe extern "system" fn settings_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        DM_GETDEFID => return LRESULT(((DC_HASDEFID << 16) | (ID_SAVE as u32)) as isize),
        WM_ERASEBKGND => return LRESULT(1),
        WM_TIMER => {
            match wparam.0 {
                TIMER_UI_ANIM => anim_step(hwnd),
                TIMER_TARGET_THUMB => {
                    let snap = {
                        let Ok(g) = UI.lock() else { return LRESULT(0) };
                        let Some(st) = g.as_ref() else { return LRESULT(0) };
                        if st.page == 2 {
                            Some((st.draft.target, st.current.last_target, st.scale))
                        } else {
                            None
                        }
                    };
                    // 缩略图抓屏放在 UI 锁外，避免 GDI 抓屏阻塞设置页消息循环。
                    if let Some((target, last_target, scale)) = snap {
                        let next = target_thumb_for(target, last_target);
                        let keep = next.is_some()
                            || (target == TargetMode::Last && last_target.is_none());
                        if keep {
                            if let Ok(mut g) = UI.lock() {
                                if let Some(st) = g.as_mut() {
                                    if st.page == 2
                                        && st.draft.target == target
                                        && st.current.last_target == last_target
                                    {
                                        st.target_thumb = next;
                                    }
                                }
                            }
                        }
                        if !crate::modal::is_open() {
                            let thumb = page2_thumb_outer();
                            let rc = RECT {
                                left: (thumb.x as f32 * scale).round() as i32,
                                top: (thumb.y as f32 * scale).round() as i32,
                                right: (thumb.right() as f32 * scale).round() as i32,
                                bottom: (thumb.bottom() as f32 * scale).round() as i32,
                            };
                            let _ = InvalidateRect(Some(hwnd), Some(&rc as *const RECT), false);
                        }
                    }
                }
                TIMER_BRAND_CLICK => {
                    let _ = KillTimer(Some(hwnd), TIMER_BRAND_CLICK);
                    if let Ok(mut g) = UI.lock() {
                        if let Some(st) = g.as_mut() {
                            if st.brand_armed {
                                st.brand_armed = false;
                                if !reduce_motion() {
                                    st.egg_anim = 1.0;
                                    let _ = SetTimer(Some(hwnd), TIMER_UI_ANIM, 16, None);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
            return LRESULT(0);
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            if let Ok(mut buffer) = BACKBUFFER.lock() {
                let bw = rc.right - rc.left;
                let bh = rc.bottom - rc.top;
                let size_ok = buffer.0.as_ref().map(|canvas| canvas.surface.width == bw && canvas.surface.height == bh).unwrap_or(false);
                if !size_ok {
                    buffer.0 = DibCanvas::new(bw, bh);
                }
                if let Ok(guard) = UI.lock() {
                    if let Some(st) = guard.as_ref() {
                        if let Some(canvas) = buffer.0.as_mut() {
                            let view = View {
                                page: st.page,
                                hover: st.hover,
                                pressed: st.pressed,
                                open_dropdown: st.open_dropdown,
                                dropdown_highlight: st.dropdown_highlight,
                                capture_slot: st.capture_slot,
                                focus_edit: st.focus_edit,
                                dirty: st.dirty,
                                save_anim: st.save_anim,
                                egg_anim: st.egg_anim,
                                nav_y_anim: st.nav_y_anim,
                                toggle_anims: st.toggle_anims,
                                dropdown_anim: st.dropdown_anim,
                                source_w: st.source_w,
                                source_h: st.source_h,
                                source_hz: st.source_hz,
                                mic_names: &st.mic_names,
                                preview: None,
                                target_thumb: st.target_thumb.as_ref(),
                            };
                            paint_settings_ui(canvas, &st.draft, &st.res, st.scale, &view);
                            if let Some(id) = st.open_dropdown {
                                draw_dropdown_popup(canvas, st, st.page, id, st.dropdown_highlight, st.dropdown_anim, st.scale);
                            }
                            canvas.blit_to(hdc, 0, 0);
                        }
                    }
                }
            }
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut c_void);
            let ctrl = HWND(lparam.0 as *mut c_void);
            let enabled = IsWindowEnabled(ctrl).as_bool();
            let (bk, fg) = if enabled { (ui::INPUT, ui::INK) } else { (ui::INPUT_DISABLED, ui::INK_DISABLED) };
            SetBkColor(hdc, ui::colorref(bk));
            SetTextColor(hdc, ui::colorref(fg));
            if let Ok(g) = UI.lock() {
                if let Some(st) = g.as_ref() {
                    return LRESULT(if enabled { st.res.brush_input.0 } else { st.res.brush_input_disabled.0 } as isize);
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC => {
            let hdc = HDC(wparam.0 as *mut c_void);
            let ctrl = HWND(lparam.0 as *mut c_void);
            let enabled = IsWindowEnabled(ctrl).as_bool();
            let (bk, fg) = if enabled { (ui::INPUT, ui::INK) } else { (ui::INPUT_DISABLED, ui::INK_DISABLED) };
            SetBkColor(hdc, ui::colorref(bk));
            SetTextColor(hdc, ui::colorref(fg));
            if let Ok(g) = UI.lock() {
                if let Some(st) = g.as_ref() {
                    return LRESULT(if enabled { st.res.brush_input.0 } else { st.res.brush_input_disabled.0 } as isize);
                }
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            let lx = (lparam.0 & 0xFFFF) as i16 as i32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut changed = false;
            let mut hand = false;
            {
                if let Ok(mut g) = UI.lock() {
                    if let Some(st) = g.as_mut() {
                        let x = lx as f32 / st.scale;
                        let y = ly as f32 / st.scale;
                        if let Some(id) = st.open_dropdown {
                            let new_hi = dropdown_geometry(st, id).and_then(|(_, list)| {
                                let count = dropdown_options(st, id).len();
                                (0..count).find(|i| popup_item_rect(list, *i).contains(x, y))
                            });
                            if let Some(hi) = new_hi {
                                hand = true;
                                if st.dropdown_highlight != hi {
                                    st.dropdown_highlight = hi;
                                    changed = true;
                                }
                            }
                        } else {
                            let new_hover = hit_test(st, x, y);
                            if st.hover != new_hover {
                                st.hover = new_hover;
                                changed = true;
                            }
                            hand = new_hover.is_some();
                        }
                    }
                }
            }
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            if let Ok(cur) = LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }) {
                SetCursor(Some(cur));
            }
            if changed {
                invalidate(hwnd);
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            let changed = if let Ok(mut g) = UI.lock() {
                if let Some(st) = g.as_mut() {
                    if st.open_dropdown.is_some() || st.pressed.is_some() {
                        false
                    } else {
                        let c = st.hover.is_some();
                        st.hover = None;
                        c
                    }
                } else {
                    false
                }
            } else {
                false
            };
            if changed {
                invalidate(hwnd);
            }
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let lx = (lparam.0 & 0xFFFF) as i16 as i32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            on_lbutton_down(hwnd, lx, ly);
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let lx = (lparam.0 & 0xFFFF) as i16 as i32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            on_lbutton_up(hwnd, lx, ly);
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            let changed = if let Ok(mut g) = UI.lock() {
                if let Some(st) = g.as_mut() {
                    let had = st.pressed.is_some();
                    st.pressed = None;
                    had
                } else {
                    false
                }
            } else {
                false
            };
            if changed {
                invalidate(hwnd);
            }
            return LRESULT(0);
        }
        WM_NCHITTEST => {
            let x = (lparam.0 & 0xFFFF) as u16 as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
            let mut pt = POINT { x, y };
            let _ = ScreenToClient(hwnd, &mut pt);
            let (top, brand, minimize, close, popup_hit) = {
                let Ok(g) = UI.lock() else { return LRESULT(HTCLIENT as isize) };
                let Some(st) = g.as_ref() else { return LRESULT(HTCLIENT as isize) };
                let lx = pt.x as f32 / st.scale;
                let ly = pt.y as f32 / st.scale;
                let brand = brand_rect().contains(lx, ly);
                let minimize = minimize_rect(st.logical_w).contains(lx, ly);
                let close = close_rect(st.logical_w).contains(lx, ly);
                let popup_hit = st
                    .open_dropdown
                    .and_then(|id| dropdown_geometry(st, id))
                    .map(|(_, list)| list.contains(lx, ly))
                    .unwrap_or(false);
                (44.0 * st.scale, brand, minimize, close, popup_hit)
            };
            if brand || minimize || close || popup_hit {
                return LRESULT(HTCLIENT as isize);
            }
            if pt.y >= 0 && (pt.y as f32) < top {
                return LRESULT(HTCAPTION as isize);
            }
            return LRESULT(HTCLIENT as isize);
        }
        WM_SETCURSOR => {
            let hit = (lparam.0 & 0xFFFF) as u16;
            if hit == HTCLIENT as u16 {
                let hand = UI
                    .lock()
                    .ok()
                    .and_then(|g| g.as_ref().map(|st| st.hover.is_some() || st.open_dropdown.is_some()))
                    .unwrap_or(false);
                if let Ok(cur) = LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }) {
                    SetCursor(Some(cur));
                    return LRESULT(1);
                }
            }
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if code == EN_CHANGE && EDIT_IDS.contains(&id) {
                let suppress = UI.lock().ok().and_then(|g| g.as_ref().map(|s| s.suppress_change)).unwrap_or(false);
                if suppress {
                    return LRESULT(0);
                }
                if id == ID_CUSTOM_W || id == ID_CUSTOM_H {
                    if let Ok(v) = get_text(hwnd, id).parse::<u32>() {
                        if let Ok(mut g) = UI.lock() {
                            if let Some(st) = g.as_mut() {
                                if id == ID_CUSTOM_W {
                                    st.draft.custom_w = v.clamp(320, 16384);
                                } else {
                                    st.draft.custom_h = v.clamp(240, 16384);
                                }
                            }
                        }
                    }
                } else if id == ID_CUSTOM_BITRATE {
                    if let Ok(v) = get_text(hwnd, id).parse::<u32>() {
                        if let Ok(mut g) = UI.lock() {
                            if let Some(st) = g.as_mut() {
                                st.draft.custom_bitrate = v.clamp(1, 200);
                            }
                        }
                    }
                } else if id == ID_COUNTDOWN_EDIT {
                    if let Ok(v) = get_text(hwnd, id).parse::<u32>() {
                        if let Ok(mut g) = UI.lock() {
                            if let Some(st) = g.as_mut() {
                                st.draft.countdown_secs = v.clamp(1, 60);
                            }
                        }
                    }
                }
                refresh_after_change(hwnd);
                return LRESULT(0);
            }
            if (code == EN_SETFOCUS || code == EN_KILLFOCUS) && EDIT_IDS.contains(&id) {
                if let Ok(mut g) = UI.lock() {
                    if let Some(st) = g.as_mut() {
                        if code == EN_SETFOCUS {
                            st.focus_edit = Some(id);
                        } else if st.focus_edit == Some(id) {
                            st.focus_edit = None;
                        }
                    }
                }
                invalidate(hwnd);
                return LRESULT(0);
            }
            if id == ID_SAVE && code == 0 {
                if is_dirty(hwnd) {
                    save(hwnd);
                } else {
                    confirm_close(hwnd);
                }
                return LRESULT(0);
            }
            if id == 2 && code == 0 {
                // IDCANCEL（Esc 经 IsDialogMessageW 转发）：无弹层和按键捕获时关闭设置窗。
                let busy = UI
                    .lock()
                    .ok()
                    .and_then(|g| g.as_ref().map(|s| s.open_dropdown.is_some() || s.capture_slot.is_some()))
                    .unwrap_or(false);
                if !busy {
                    confirm_close(hwnd);
                }
                return LRESULT(0);
            }
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let (dropdown_open, capturing) = UI
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|s| (s.open_dropdown.is_some(), s.capture_slot.is_some())))
                .unwrap_or((false, false));
            if dropdown_open {
                if handle_dropdown_key(hwnd, (wparam.0 & 0xFF) as u16) {
                    return LRESULT(0);
                }
            } else if capturing {
                handle_capture_key(hwnd, message, wparam);
                return LRESULT(0);
            } else if (wparam.0 & 0xFF) as u16 == VK_ESCAPE.0 {
                confirm_close(hwnd);
                return LRESULT(0);
            }
        }
        WM_KILLFOCUS => {
            return LRESULT(0);
        }
        WM_SIZE => {
            if wparam.0 == 1 {
                // SIZE_MINIMIZED：最小化时停掉缩略图定时器并释放整窗 DIB 后备缓冲。
                let _ = KillTimer(Some(hwnd), TIMER_TARGET_THUMB);
                if let Ok(mut buffer) = BACKBUFFER.lock() {
                    buffer.0 = None;
                }
                if let Ok(mut cache) = BRAND_CACHE.lock() {
                    *cache = (0, Vec::new());
                }
            } else {
                let _ = SetTimer(Some(hwnd), TIMER_TARGET_THUMB, THUMB_REFRESH_MS, None);
            }
            return LRESULT(0);
        }
        WM_CLOSE => {
            confirm_close(hwnd);
            return LRESULT(0);
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), TIMER_TARGET_THUMB);
            if let Ok(mut buffer) = BACKBUFFER.lock() {
                buffer.0 = None;
            }
            if let Ok(mut cache) = BRAND_CACHE.lock() {
                *cache = (0, Vec::new());
            }
            if let Ok(mut guard) = UI.lock() {
                let _ = guard.take();
            }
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
    unsafe {
        let (capturing, dropdown_open) = UI
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|s| (s.capture_slot.is_some(), s.open_dropdown.is_some())))
            .unwrap_or((false, false));
        if capturing {
            if message.message == WM_KEYDOWN || message.message == WM_SYSKEYDOWN {
                handle_capture_key(hwnd, message.message, message.wParam);
                return true;
            }
            if message.message == WM_CHAR || message.message == WM_SYSCHAR {
                return true;
            }
        }
        if dropdown_open && message.message == WM_KEYDOWN {
            if handle_dropdown_key(hwnd, (message.wParam.0 & 0xFF) as u16) {
                return true;
            }
        }
        IsDialogMessageW(hwnd, message).as_bool()
    }
}

// ---------------------------------------------------------------------------
// 测试与离线预览
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn render_preview_scaled(page: usize, settings: &Settings, scale: f32) -> Option<Surface> {
        let res = Resources::new((96.0 * scale).round() as i32);
        let draft = DraftState::from_settings(settings, 0);
        let mic_names = vec!["系统默认麦克风".to_string()];
        let fields = PreviewFields {
            dir: settings.output_dir.to_string_lossy().to_string(),
            custom_w: draft.custom_w.to_string(),
            custom_h: draft.custom_h.to_string(),
            custom_bitrate: draft.custom_bitrate.to_string(),
            countdown: draft.countdown_secs.to_string(),
        };
        let view = View {
            page,
            hover: None,
            pressed: None,
            open_dropdown: None,
            dropdown_highlight: 0,
            capture_slot: None,
            focus_edit: None,
            dirty: false,
            save_anim: 1.0,
            egg_anim: 0.0,
            nav_y_anim: nav_rect(page).y as f32,
            toggle_anims: toggle_anims_from_draft(&draft),
            dropdown_anim: 1.0,
            source_w: 1920,
            source_h: 1080,
            source_hz: 60,
            mic_names: &mic_names,
            preview: Some(&fields),
            target_thumb: None,
        };
        paint_preview(&res, scale, &draft, &view)
    }

    fn paint_preview(res: &Resources, scale: f32, draft: &DraftState, view: &View<'_>) -> Option<Surface> {
        let canvas_w = (WIN_W as f32 * scale).round() as i32;
        let canvas_h = (WIN_H as f32 * scale).round() as i32;
        let mut canvas = DibCanvas::new(canvas_w, canvas_h)?;
        paint_settings_ui(&mut canvas, draft, res, scale, view);
        canvas.read_back_pixels();
        Some(Surface {
            width: canvas.surface.width,
            height: canvas.surface.height,
            pixels: canvas.surface.pixels.clone(),
        })
    }

    fn pixel_channels(p: u32) -> (u8, u8, u8) {
        (((p >> 16) & 0xff) as u8, ((p >> 8) & 0xff) as u8, (p & 0xff) as u8)
    }

    fn near_white_ratio(surface: &Surface) -> f64 {
        let mut white = 0u64;
        for p in &surface.pixels {
            let (r, g, b) = pixel_channels(*p);
            if r >= 245 && g >= 243 && b >= 232 {
                white += 1;
            }
        }
        white as f64 / surface.pixels.len().max(1) as f64
    }

    fn mean_abs_diff(previous: Option<&Surface>, current: &Surface) -> f64 {
        let Some(previous) = previous else { return 0.0 };
        if previous.width != current.width || previous.height != current.height || previous.pixels.len() != current.pixels.len() {
            return 0.0;
        }
        let mut sum = 0u64;
        for (a, b) in previous.pixels.iter().zip(current.pixels.iter()) {
            let (ar, ag, ab) = pixel_channels(*a);
            let (br, bg, bb) = pixel_channels(*b);
            sum += ((ar as i32 - br as i32).unsigned_abs()
                + (ag as i32 - bg as i32).unsigned_abs()
                + (ab as i32 - bb as i32).unsigned_abs()) as u64;
        }
        sum as f64 / (current.pixels.len() as f64 * 3.0)
    }

    fn glyph_ink_rows(scale: f32) -> (i32, i32, i32, i32) {
        let res = Resources::new((96.0 * scale).round() as i32);
        let canvas_w = (WIN_W as f32 * scale).round() as i32;
        let canvas_h = (WIN_H as f32 * scale).round() as i32;
        let Some(mut canvas) = DibCanvas::new(canvas_w, canvas_h) else { return (-1, -1, -1, -1) };
        canvas.surface.fill(ui::INPUT);
        // 画布最外圈补 1px 描边，确保浅色设置窗在白色背景上轮廓清晰。
    {
        let sf = &mut canvas.surface;
        let sw = sf.width as f32;
        let sh = sf.height as f32;
        sf.stroke_round_rect(0.5, 0.5, sw - 1.0, sh - 1.0, 0.0, 1.0, ui::BORDER_STRONG, 0.85);
    }
    canvas.flush_pixels();

        let field = page0_dir_field();
        let edit = edit_inner(field);
        let scale_i = |v: i32| (v as f32 * scale).round() as i32;
        let rect = RECT {
            left: scale_i(edit.x),
            top: scale_i(edit.y),
            right: scale_i(edit.right()),
            bottom: scale_i(edit.bottom()),
        };
        canvas.draw_text(
            res.font_body,
            "Ag y p g 目录 123456",
            rect,
            ui::INK,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        canvas.read_back_pixels();

        let mut ink_top: Option<i32> = None;
        let mut ink_bottom: Option<i32> = None;
        for y in rect.top..rect.bottom {
            let mut dark = false;
            for x in rect.left..rect.right {
                let idx = (y * canvas_w + x) as usize;
                if idx >= canvas.surface.pixels.len() { continue; }
                let (r, g, b) = pixel_channels(canvas.surface.pixels[idx]);
                if (r as u16 + g as u16 + b as u16) < 450 {
                    dark = true;
                    break;
                }
            }
            if dark {
                ink_top = ink_top.or(Some(y));
                ink_bottom = Some(y);
            }
        }
        match (ink_top, ink_bottom) {
            (Some(top), Some(bottom)) => {
                let top_gap = top - rect.top;
                let bottom_gap = rect.bottom - bottom;
                let asymmetry = (top_gap - bottom_gap).abs();
                (top_gap, bottom_gap, asymmetry, rect.bottom - rect.top)
            }
            _ => (-1, -1, -1, rect.bottom - rect.top),
        }
    }

    fn write_offline_ui_metrics(out: &std::path::Path) {
        let settings = Settings::default();
        let mut lines = vec![
            String::from("RECFrame round5 offline UI metrics"),
            String::from("method=in-memory GDI/DIB only; no visible window, focus change, keyboard/mouse injection, or real monitor sample."),
        ];
        let mut previous: Option<Surface> = None;

        for scale in [1.0f32, 1.25, 1.5] {
            let res = Resources::new((96.0 * scale).round() as i32);
            for page in 0..4 {
                let draft = DraftState::from_settings(&settings, 0);
                let mic_names = vec!["系统默认麦克风".to_string()];
                let fields = PreviewFields {
                    dir: settings.output_dir.to_string_lossy().to_string(),
                    custom_w: draft.custom_w.to_string(),
                    custom_h: draft.custom_h.to_string(),
                    custom_bitrate: draft.custom_bitrate.to_string(),
                    countdown: draft.countdown_secs.to_string(),
                };
                let view = View {
                    page,
                    hover: None,
                    pressed: None,
                    open_dropdown: None,
                    dropdown_highlight: 0,
                    capture_slot: None,
                    focus_edit: None,
                    dirty: false,
                    save_anim: 1.0,
                    egg_anim: 0.0,
                    nav_y_anim: nav_rect(page).y as f32,
                    toggle_anims: toggle_anims_from_draft(&draft),
                    dropdown_anim: 1.0,
                    source_w: 1920,
                    source_h: 1080,
                    source_hz: 60,
                    mic_names: &mic_names,
                    preview: Some(&fields),
                    target_thumb: None,
                };
                let Some(surface) = paint_preview(&res, scale, &draft, &view) else { continue };
                let diff = mean_abs_diff(previous.as_ref(), &surface);
                let white = near_white_ratio(&surface);
                lines.push(format!(
                    "id=idle_page={page} scale={scale:.2} px={}x{} near_white={:.6} mean_abs_diff={:.6} anomaly={}",
                    surface.width,
                    surface.height,
                    white,
                    diff,
                    diff > 30.0 || white > 0.95
                ));
                previous = Some(surface);
            }
        }

        {
            let scale = 1.0f32;
            let res = Resources::new((96.0 * scale).round() as i32);
            let mut draft = DraftState::from_settings(&settings, 0);
            let mic_names = vec!["系统默认麦克风".to_string()];
            let mut fields = PreviewFields {
                dir: settings.output_dir.to_string_lossy().to_string(),
                custom_w: draft.custom_w.to_string(),
                custom_h: draft.custom_h.to_string(),
                custom_bitrate: draft.custom_bitrate.to_string(),
                countdown: draft.countdown_secs.to_string(),
            };
            let thumb = crate::targets::Thumb {
                w: 192,
                h: 108,
                pixels: vec![ui::pack_opaque(ui::ACCENT); 192 * 108],
            };
            let cases: Vec<(String, ViewStatePatch)> = vec![
                (String::from("hover_toggle_autostart"), ViewStatePatch { hover: Some(Action::Toggle(ID_AUTOSTART)), pressed: None, open: None, focus: None, dirty: false, save_anim: 1.0, thumb: false }),
                (String::from("pressed_toggle_autostart"), ViewStatePatch { hover: None, pressed: Some(Action::Toggle(ID_AUTOSTART)), open: None, focus: None, dirty: false, save_anim: 1.0, thumb: false }),
                (String::from("dropdown_open_target"), ViewStatePatch { hover: None, pressed: None, open: Some(ID_TARGET_MOUSE), focus: None, dirty: true, save_anim: 1.0, thumb: false }),
                (String::from("focus_directory_edit"), ViewStatePatch { hover: None, pressed: None, open: None, focus: Some(ID_DIR_EDIT), dirty: true, save_anim: 1.0, thumb: false }),
                (String::from("toggle_autostart_off"), ViewStatePatch { hover: None, pressed: None, open: None, focus: None, dirty: true, save_anim: 1.0, thumb: false }),
                (String::from("toggle_autostart_on"), ViewStatePatch { hover: None, pressed: None, open: None, focus: None, dirty: true, save_anim: 1.0, thumb: false }),
                (String::from("target_thumb_refresh"), ViewStatePatch { hover: None, pressed: None, open: None, focus: None, dirty: true, save_anim: 1.0, thumb: true }),
            ];
            for (label, patch) in cases {
                let page = if label.contains("target") || label.contains("thumb") { 2 } else { 0 };
                draft.autostart = !label.contains("off");
                fields.dir = if label.contains("focus") { String::from("D:\\Record\\测试目录 2026") } else { settings.output_dir.to_string_lossy().to_string() };
                let view = View {
                    page,
                    hover: patch.hover,
                    pressed: patch.pressed,
                    open_dropdown: patch.open,
                    dropdown_highlight: 1,
                    capture_slot: None,
                    focus_edit: patch.focus,
                    dirty: patch.dirty,
                    save_anim: patch.save_anim,
                    egg_anim: 0.0,
                    nav_y_anim: nav_rect(page).y as f32,
                    toggle_anims: toggle_anims_from_draft(&draft),
                    dropdown_anim: 1.0,
                    source_w: 1920,
                    source_h: 1080,
                    source_hz: 60,
                    mic_names: &mic_names,
                    preview: Some(&fields),
                    target_thumb: patch.thumb.then_some(&thumb),
                };
                let Some(surface) = paint_preview(&res, scale, &draft, &view) else { continue };
                let diff = mean_abs_diff(previous.as_ref(), &surface);
                let white = near_white_ratio(&surface);
                lines.push(format!(
                    "id={label} scale={scale:.2} px={}x{} near_white={:.6} mean_abs_diff={:.6} anomaly={}",
                    surface.width, surface.height, white, diff,
                    diff > 30.0 || white > 0.95
                ));
                previous = Some(surface);
            }
        }

        for fps in [30u32, 60] {
            let scale = 1.0f32;
            let res = Resources::new((96.0 * scale).round() as i32);
            let draft = DraftState::from_settings(&settings, 0);
            let mic_names = vec!["系统默认麦克风".to_string()];
            let fields = PreviewFields {
                dir: settings.output_dir.to_string_lossy().to_string(),
                custom_w: draft.custom_w.to_string(),
                custom_h: draft.custom_h.to_string(),
                custom_bitrate: draft.custom_bitrate.to_string(),
                countdown: draft.countdown_secs.to_string(),
            };
            let mut max_diff = 0.0f64;
            let mut max_white = 0.0f64;
            for i in 0..fps {
                let save_anim = i as f32 / (fps as f32 - 1.0);
                let view = View {
                    page: 0,
                    hover: None,
                    pressed: None,
                    open_dropdown: None,
                    dropdown_highlight: 0,
                    capture_slot: None,
                    focus_edit: None,
                    dirty: true,
                    save_anim,
                    egg_anim: 0.0,
                    nav_y_anim: nav_rect(0).y as f32,
                    toggle_anims: toggle_anims_from_draft(&draft),
                    dropdown_anim: 1.0,
                    source_w: 1920,
                    source_h: 1080,
                    source_hz: 60,
                    mic_names: &mic_names,
                    preview: Some(&fields),
                    target_thumb: None,
                };
                let Some(surface) = paint_preview(&res, scale, &draft, &view) else { continue };
                let diff = mean_abs_diff(previous.as_ref(), &surface);
                let white = near_white_ratio(&surface);
                max_diff = max_diff.max(diff);
                max_white = max_white.max(white);
                previous = Some(surface);
            }
            lines.push(format!(
                "id=save_fadein timeline_fps={fps} frames={fps} max_mean_abs_diff={max_diff:.6} max_near_white={max_white:.6} anomaly={}",
                max_diff > 30.0 || max_white > 0.95
            ));
        }

        for scale in [1.0f32, 1.5] {
            let (top_gap, bottom_gap, asymmetry, field_h) = glyph_ink_rows(scale);
            lines.push(format!(
                "id=glyph_ink_baseline scale={scale:.2} field_px={field_h} top_gap_px={top_gap} bottom_gap_px={bottom_gap} asymmetry_px={asymmetry} over_2px={}",
                asymmetry > 2
            ));
        }

        lines.push(String::from("offline_pixel_covered=four pages, hover, pressed, dropdown open, focus/edit, toggle off/on, target thumbnail, save fade-in 30/60 sample frames."));
        lines.push(String::from("not_pixel_rendered_offline=minimized window, update modal, tray icon/menu, layered red border and timecode. Minimize path clears backbuffer and kills thumbnail timer in WM_SIZE; overlay geometry/animation is covered by overlay unit tests; modal remains a separate child-window path."));
        lines.push(String::from("boundary=these DIB snapshots are not real monitor capture, real DWM composition timing, or physical keyboard/pointer events; fps labels are offline sample counts only."));
        let _ = std::fs::write(out.join("offline_ui_metrics_round5.txt"), lines.join("\r\n"));
    }

    struct ViewStatePatch {
        hover: Option<Action>,
        pressed: Option<Action>,
        open: Option<i32>,
        focus: Option<i32>,
        dirty: bool,
        save_anim: f32,
        thumb: bool,
    }

    #[test]
    fn hold_stop_keeps_four_presets_and_maps_old_values() {
        for ms in recframe_core::settings::HOLD_STOP_CHOICES {
            assert!(recframe_core::settings::hold_stop_is_preset(*ms));
        }
        assert!(!recframe_core::settings::hold_stop_is_preset(800));
        assert_eq!(normalize_hold_stop(1200), 1000);
        assert_eq!(normalize_hold_stop(0), 0);
        assert_eq!(hold_stop_label(500), "0.5 秒");
    }

    #[test]
    fn sound_style_key_describe_roundtrip() {
        for style in SoundStyle::all() {
            assert_eq!(SoundStyle::from_key(style.key()), Some(style));
            assert!(!style.describe().is_empty());
        }
    }

    #[test]
    fn dropdown_option_lists_cover_nine_settings() {
        let ids = [
            ID_FPS,
            ID_RESOLUTION,
            ID_CODEC,
            ID_BITRATE,
            ID_MIC_DEVICE,
            ID_HOLD_STOP,
            ID_BORDER_WIDTH,
            ID_SOUND_STYLE,
            ID_TARGET_MOUSE,
        ];
        let counts: Vec<usize> = ids.iter().map(|id| dropdown_option_count(*id, 0)).collect();
        assert!(counts.iter().all(|count| *count > 0));
        assert_eq!(
            counts,
            [FPS_CHOICES.len() + 1, RESOLUTION_CHOICES.len() + 2, 2, BITRATE_CHOICES.len() + 2, 1, 4, 3, 7, 3]
        );
    }

    #[test]
    fn settings_window_clamps_to_work_area() {
        assert_eq!(clamped_settings_size(1920, 1080, 1.0), (780, 560));
        assert_eq!(clamped_settings_size(1920, 1040, 1.25), (780, 560));
        assert_eq!(clamped_settings_size(1366, 700, 1.25), (780, 528));
        let (w, h) = clamped_settings_size(800, 600, 1.0);
        assert!(w <= 780 && h <= 560 && w >= 500 && h >= 400);
    }

    #[test]
    fn preview_border_pixels_follow_three_widths() {
        assert_eq!(border_preview_px(BorderWidth::Thin, 1.0), 2.0);
        assert_eq!(border_preview_px(BorderWidth::Normal, 1.0), 3.5);
        assert_eq!(border_preview_px(BorderWidth::Thick, 1.0), 6.0);
        assert_eq!(border_preview_px(BorderWidth::Thin, 1.25), 2.5);
    }

    #[test]
    fn save_anim_moves_toward_target_and_clamps() {
        assert_eq!(move_toward(0.0, 1.0, 0.2), 0.2);
        assert_eq!(move_toward(1.0, 0.0, 0.2), 0.8);
        assert_eq!(move_toward(0.9, 1.0, 0.2), 1.0);
        assert_eq!(move_toward(0.1, 0.0, 0.2), 0.0);
    }

    #[test]
    fn conflicting_start_pause_combo_is_reported_without_probe() {
        let settings = Settings::default();
        let mut draft = DraftState::from_settings(&settings, 0);
        draft.pause_key = draft.start_key;
        draft.pause_mods = draft.start_mods;
        let mut calls = 0usize;
        let msg = conflict_message(&draft, &settings, &mut |_| {
            calls += 1;
            true
        });
        assert!(msg.starts_with("冲突："));
        assert!(msg.contains("开始/结束与暂停/继续"));
        assert_eq!(calls, 0);
    }

    #[test]
    fn occupied_hotkey_seam_reports_external_conflict() {
        let settings = Settings::default();
        let mut draft = DraftState::from_settings(&settings, 0);
        draft.start_key = 0x70;
        draft.start_mods = 0;
        let msg = conflict_message(&draft, &settings, &mut |_| false);
        assert!(msg.contains("已被系统或其他程序占用"));
    }

    #[test]
    fn arrow_keys_are_not_recordable_hotkeys() {
        assert!(key_from_vk(0x25).is_none());
        assert!(key_from_vk(VK_UP.0 as u32).is_none());
        assert!(key_from_vk(0x27).is_none());
        assert!(key_from_vk(VK_DOWN.0 as u32).is_none());
    }

    #[test]
    fn free_hotkey_seam_reports_no_conflict() {
        let settings = Settings::default();
        let mut draft = DraftState::from_settings(&settings, 0);
        draft.start_key = 0x70;
        draft.start_mods = 0;
        let msg = conflict_message(&draft, &settings, &mut |_| true);
        assert!(msg.is_empty());
    }

    #[test]
    fn reduced_motion_settle_is_immediate_target() {
        assert_eq!(settle_save_anim(true, true, 0.0), 1.0);
        assert_eq!(settle_save_anim(false, true, 1.0), 0.0);
        assert_eq!(settle_save_anim(true, false, 0.4), 0.4);
    }

    #[test]
    fn ease_out_cubic_clamps_and_eases_fast_out() {
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert!(ease_out_cubic(0.5) > 0.5);
        assert_eq!(ease_out_cubic(2.0), 1.0);
        assert_eq!(ease_out_cubic(-1.0), 0.0);
    }

    #[test]
    fn compact_layout_rects_stay_inside_window() {
        let min = minimize_rect(WIN_W);
        let close = close_rect(WIN_W);
        assert_eq!(close.right(), WIN_W - 12);
        assert!(min.right() < close.x);
        assert!(brand_rect().right() <= 168);
        assert!(nav_rect(3).bottom() < save_rect(WIN_H).y);
        assert!(save_rect(WIN_H).bottom() < WIN_H - 27);
        for (id, page) in [
            (ID_FPS, 2),
            (ID_RESOLUTION, 2),
            (ID_CODEC, 2),
            (ID_BITRATE, 2),
            (ID_MIC_DEVICE, 3),
            (ID_HOLD_STOP, 1),
            (ID_TARGET_MOUSE, 2),
            (ID_BORDER_WIDTH, 3),
            (ID_SOUND_STYLE, 3),
        ] {
            if let Some(f) = dropdown_rect(page, id, WIN_W) {
                assert!(f.right() <= WIN_W - 22 - PAD_R);
                assert!(f.x >= CONTENT_X);
            }
        }
    }


    #[test]
    fn page0_dir_row_fills_card_to_right_edge() {
        let field = page0_dir_field();
        let browse = page0_browse_rect();
        let card_right = content_right(WIN_W);
        assert_eq!(browse.right(), card_right - PAD_R);
        assert_eq!(browse.x - field.right(), 12);
        assert_eq!(field.right(), browse.x - 12);
        assert!(field.x > CONTENT_X + PAD_R);
        assert_eq!(field.y, browse.y);
    }

    #[test]
    fn page1_shortcut_is_one_combo_slot_without_external_modifiers() {
        for row_y in [76, 120] {
            let key = page1_key_rect(row_y);
            let label = Frame::new(CONTENT_X + PAD_R, row_y, 190, ROW_H);
            assert_eq!(key.y, row_y + 8);
            assert_eq!(key.h, 28);
            assert!(key.w >= 220, "combo slot too narrow: {}", key.w);
            assert!(key.right() <= content_right(WIN_W) - PAD_R);
            assert!(label.right() < key.x);
        }
    }

    #[test]
    fn page2_thumbnail_stays_inside_card_and_clear_of_label() {
        let card1 = Frame::new(CONTENT_X, 76, content_right(WIN_W) - CONTENT_X, 170);
        let label = Frame::new(CONTENT_X + PAD_R, 88, 180, 28);
        let outer = page2_thumb_outer();
        let thumb = page2_thumb_inner();
        let card2 = Frame::new(CONTENT_X, 260, content_right(WIN_W) - CONTENT_X, 232);
        let right_text = Frame::new(416, 130, content_right(WIN_W) - PAD_R - 416, 28);

        assert!(outer.x >= card1.x && outer.right() <= card1.right());
        assert!(outer.y >= card1.y && outer.bottom() <= card1.bottom());
        assert!(outer.bottom() + 10 <= card1.bottom(), "thumbnail touches card bottom");
        assert!(outer.y >= label.bottom());
        assert_eq!(thumb.w * 9, thumb.h * 16);
        assert!(thumb.w == 192 && thumb.h == 108);
        assert!(thumb.x >= outer.x && thumb.right() <= outer.right());
        assert!(thumb.y >= outer.y && thumb.bottom() <= outer.bottom());
        assert!(outer.right() < right_text.x);
        assert_eq!(right_text.right(), content_right(WIN_W) - PAD_R);
        assert!(card2.bottom() + 12 <= WIN_H - 20);
        assert!(page2_row_y(5) + 44 <= card2.bottom());
    }

    #[test]
    fn page3_preview_is_strict_16_9_and_cards_fit_page() {
        let res = Resources::new(96);
        let Some(canvas) = DibCanvas::new(WIN_W, WIN_H) else { return };
        let right_labels = [
            "显示取景红框与时间码",
            "将取景边框录入成片",
            "将时间码录入成片",
            "播放录制提示音",
        ];
        let measured = right_labels
            .iter()
            .map(|text| canvas.measure_text(res.font_body, text).0)
            .max()
            .unwrap_or(0);

        let scene = Frame::new(204, 92, 272, 153);
        let left = Frame::new(CONTENT_X, 76, 300, 230);
        let border_row = page3_border_dropdown();
        let right = Frame::new(502, 76, 256, 230);
        let label = Frame::new(right.x + PAD_R, page3_toggle_row(0) + 4, 168, ROW_H);
        let track = Frame::new(right.right() - PAD_R - 38, page3_toggle_row(0) + (page3_toggle_h() - 22) / 2, 38, 22);
        let sound = Frame::new(CONTENT_X, 318, content_right(WIN_W) - CONTENT_X, 56);
        let sound_row = page3_sound_dropdown(WIN_W);
        let mic = Frame::new(CONTENT_X, 386, content_right(WIN_W) - CONTENT_X, 148);
        let mic_row = page3_mic_dropdown(WIN_W);

        assert_eq!(scene.w * 9, scene.h * 16);
        assert!(scene.h > 108);
        assert!(scene.w * scene.h > 258 * 108);
        assert!(left.right() <= right.x);
        assert!(right.right() <= content_right(WIN_W));
        assert!(left.bottom() <= WIN_H - 20);
        assert!(border_row.bottom() + 10 <= left.bottom(), "border row touches card bottom");
        assert!(measured <= label.w, "measured={}, label_w={}", measured, label.w);
        assert!(label.w >= 152, "fallback-safe label_w={}", label.w);
        assert!(label.right() + 8 <= track.x);
        assert!(right.bottom() == 306);
        for i in 0..4 {
            let row = page3_toggle_row(i);
            let row_label = Frame::new(right.x + PAD_R, row + 4, 168, ROW_H);
            let row_track = Frame::new(right.right() - PAD_R - 38, row + (page3_toggle_h() - 22) / 2, 38, 22);
            assert!(row >= right.y && row + page3_toggle_h() <= right.bottom(), "row {i} outside card");
            assert!(row_label.right() + 8 <= row_track.x, "row {i} label overlaps toggle");
        }
        assert!(sound.y > left.bottom());
        assert!(sound_row.y >= sound.y + 10 && sound_row.bottom() + 10 <= sound.bottom());
        assert!(mic.y > sound.bottom());
        assert!(mic_row.bottom() + 16 <= mic.bottom());
        assert!(mic.bottom() + 20 <= WIN_H);
    }

    #[test]
    fn edit_control_text_baseline_is_pushed_down_inside_field() {
        let field = page0_dir_field();
        let edit = edit_inner(field);
        let top = edit.y - field.y;
        let bottom = field.bottom() - edit.bottom();
        // 原生单行 EDIT 的文字贴控件顶部排；控件中心比字段中心低 2px，文字才和标签、按钮同一基线。
        assert_eq!(top, 6);
        assert_eq!(bottom, 2);
        assert_eq!(edit.h, 20);
        assert!(edit.bottom() <= field.bottom());
    }

    #[test]
    fn layout_holds_at_common_logical_dpi_scales() {
        for scale in [1.0f32, 1.25, 1.5] {
            let scale_i = |v: i32| (v as f32 * scale).round() as i32;
            let scene_logical = Frame::new(204, 92, 272, 153);
            let scene = Frame::new(scale_i(scene_logical.x), scale_i(scene_logical.y), scale_i(scene_logical.w), scale_i(scene_logical.h));
            let left = Frame::new(scale_i(CONTENT_X), scale_i(76), scale_i(300), scale_i(230));
            let right = Frame::new(scale_i(502), scale_i(76), scale_i(256), scale_i(230));
            let row_y = page3_toggle_row(0);
            let label = Frame::new(right.x + scale_i(PAD_R), scale_i(row_y + 4), scale_i(168), scale_i(ROW_H));
            let track = Frame::new(
                right.right() - scale_i(PAD_R) - scale_i(38),
                scale_i(row_y) + (scale_i(page3_toggle_h()) - scale_i(22)) / 2,
                scale_i(38),
                scale_i(22),
            );

            assert_eq!(scene_logical.w * 9, scene_logical.h * 16);
            assert!(i32::abs(scene.w * 9 - scene.h * 16) <= 16, "scale {scale}");
            assert!(left.right() <= right.x, "scale {scale}");
            assert!(right.right() <= scale_i(content_right(WIN_W)), "scale {scale}");
            assert!(label.right() + scale_i(8) <= track.x, "scale {scale}");
            assert!(scene.right() <= right.x || scene.bottom() <= left.y, "scale {scale}");
            assert!(scene.bottom() + scale_i(8) <= scale_i(258), "scale {scale}");
        }
    }

    #[test]
    #[ignore]
    fn dump_ui_previews() {
        let Some(dir) = std::env::var_os("RECFRAME_DUMP_PREVIEW_DIR") else {
            return;
        };
        let out = std::path::PathBuf::from(dir);
        let scale = std::env::var("RECFRAME_DUMP_SCALE")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(1.0)
            .clamp(1.0, 2.0);
        let scale_tag = format!("{:.2}", scale).replace('.', "_");
        write_offline_ui_metrics(&out);
        let settings = Settings::default();
        for page in 0..4 {
            if let Some(surface) = render_preview_scaled(page, &settings, scale) {
                ui::save_surface_bmp(&out.join(format!("settings_page_{page}_scale_{scale_tag}.bmp")), &surface).unwrap();
            }
        }
        let mut draft = DraftState::from_settings(&settings, 0);
        draft.target = TargetMode::Ask;
        let mic_names = vec!["系统默认麦克风".to_string()];
        let cw = (WIN_W as f32 * scale).round() as i32;
        let ch = (WIN_H as f32 * scale).round() as i32;
        if let Some(mut canvas) = DibCanvas::new(cw, ch) {
            let res_scaled = Resources::new((96.0 * scale).round() as i32);
            let view = View {
                page: 2,
                hover: None,
                pressed: None,
                open_dropdown: Some(ID_TARGET_MOUSE),
                dropdown_highlight: 1,
                capture_slot: None,
                focus_edit: None,
                dirty: true,
                save_anim: 1.0,
                egg_anim: 0.0,
                nav_y_anim: nav_rect(2).y as f32,
                toggle_anims: toggle_anims_from_draft(&draft),
                dropdown_anim: 1.0,
                source_w: 1920,
                source_h: 1080,
                source_hz: 60,
                mic_names: &mic_names,
                preview: None,
                target_thumb: None,
            };
            paint_settings_ui(&mut canvas, &draft, &res_scaled, scale, &view);
            let dummy_res = Resources::new((96.0 * scale).round() as i32);
            let toggle_anims = toggle_anims_from_draft(&draft);
            let st = UiState {
                hwnd: HWND::default(),
                current: settings.clone(),
                draft,
                mic_ids: vec![String::new()],
                mic_names,
                page: 2,
                scale,
                logical_w: WIN_W,
                logical_h: WIN_H,
                res: dummy_res,
                hover: None,
                pressed: None,
                open_dropdown: Some(ID_TARGET_MOUSE),
                dropdown_highlight: 1,
                focus_edit: None,
                capture_slot: None,
                last_brand_click: None,
                dirty: true,
                suppress_change: false,
                target_thumb: None,
                save_anim: 1.0,
                egg_anim: 0.0,
                nav_y_anim: nav_rect(2).y as f32,
                toggle_anims,
                dropdown_anim: 1.0,
                last_anim_tick: std::time::Instant::now(),
                source_w: 1920,
                source_h: 1080,
                source_hz: 60,
                brand_armed: false,
            };
            draw_dropdown_popup(&mut canvas, &st, 2, ID_TARGET_MOUSE, 1, 1.0, scale);
            canvas.read_back_pixels();
            let surface = Surface {
                width: canvas.surface.width,
                height: canvas.surface.height,
                pixels: canvas.surface.pixels.clone(),
            };
            let _ = ui::save_surface_bmp(&out.join("settings_dropdown.bmp"), &surface);
            drop(st);
        }
    }

    #[test]
    fn record_toggles_default_off_and_follow_border_visibility() {
        let settings = Settings::default();
        let mut draft = DraftState::from_settings(&settings, 0);
        assert!(!draft.record_border);
        assert!(!draft.record_control_bar);
        assert!(!toggle_disabled(&draft, ID_RECORD_BORDER));
        assert!(!toggle_disabled(&draft, ID_RECORD_BAR));

        assert!(toggle_draft(&mut draft, ID_RECORD_BORDER));
        assert!(toggle_draft(&mut draft, ID_RECORD_BAR));
        assert!(draft.record_border && draft.record_control_bar);

        assert!(toggle_draft(&mut draft, ID_SHOW_BORDER));
        assert!(!draft.show_border);
        assert!(toggle_disabled(&draft, ID_RECORD_BORDER));
        assert!(toggle_disabled(&draft, ID_RECORD_BAR));
        assert!(!toggle_draft(&mut draft, ID_RECORD_BORDER));
        assert!(!toggle_draft(&mut draft, ID_RECORD_BAR));
        assert!(draft.record_border && draft.record_control_bar);
    }

    fn make_test_ui_state(page: usize, draft: DraftState) -> UiState {
        let toggle_anims = toggle_anims_from_draft(&draft);
        UiState {
            hwnd: HWND::default(),
            current: Settings::default(),
            draft,
            mic_ids: vec![String::new()],
            mic_names: vec!["系统默认麦克风".to_string()],
            page,
            scale: 1.0,
            logical_w: WIN_W,
            logical_h: WIN_H,
            res: Resources::new(96),
            hover: None,
            pressed: None,
            open_dropdown: None,
            dropdown_highlight: 0,
            focus_edit: None,
            capture_slot: None,
            last_brand_click: None,
            dirty: false,
            suppress_change: false,
            target_thumb: None,
            save_anim: 0.0,
            egg_anim: 0.0,
            nav_y_anim: nav_rect(page).y as f32,
            toggle_anims,
            dropdown_anim: 0.0,
            last_anim_tick: std::time::Instant::now(),
            brand_armed: false,
            source_w: 1920,
            source_h: 1080,
            source_hz: 60,
        }
    }

    #[test]
    fn nav_and_toggle_damp_are_interruptible_and_converge() {
        let start = nav_rect(0).y as f32;
        let target_a = nav_rect(3).y as f32;
        let mut cur = start;
        for _ in 0..3 {
            cur = damp(cur, target_a, 24.0, 0.016);
        }
        assert!(cur > start && cur < target_a);
        // 中途打断反向滑回第 1 项，直接从当前位置转向而非等待播完。
        let target_b = nav_rect(1).y as f32;
        let after_reverse = damp(cur, target_b, 24.0, 0.016);
        assert!(after_reverse < cur);
        for _ in 0..40 {
            cur = damp(cur, target_b, 24.0, 0.016);
        }
        assert!((cur - target_b).abs() < 0.05);

        let draft = DraftState::from_settings(&Settings::default(), 0);
        let anims = toggle_anims_from_draft(&draft);
        assert_eq!(anims.len(), TOGGLE_IDS.len());
        for (i, &id) in TOGGLE_IDS.iter().enumerate() {
            assert_eq!(toggle_index(id), Some(i));
            assert!(anims[i] == 0.0 || anims[i] == 1.0);
        }
    }

    #[test]
    fn page3_audio_toggle_hit_zones_match_painted_rows() {
        let settings = Settings::default();
        let mut draft = DraftState::from_settings(&settings, 0);
        draft.record_microphone = false;
        let st = make_test_ui_state(3, draft);
        let zones = hit_zones(&st);
        let right = content_right(WIN_W) - PAD_R;
        let sys_zone = zones.iter().find(|(_, a)| *a == Action::Toggle(ID_SOUND_SYSTEM)).unwrap().0;
        let mic_zone = zones.iter().find(|(_, a)| *a == Action::Toggle(ID_MIC)).unwrap().0;
        assert_eq!(sys_zone, toggle_zone(right, PAGE3_AUDIO_CARD_Y, ROW_H));
        assert_eq!(mic_zone, toggle_zone(right, PAGE3_MIC_ROW_Y, ROW_H));
        assert!(zones.iter().all(|(_, a)| *a != Action::Dropdown(ID_MIC_DEVICE)));
        drop(st);

        let mut draft_on = DraftState::from_settings(&settings, 0);
        draft_on.record_microphone = true;
        let st_on = make_test_ui_state(3, draft_on);
        assert!(hit_zones(&st_on).iter().any(|(_, a)| *a == Action::Dropdown(ID_MIC_DEVICE)));
    }

    #[test]
    fn disabled_controls_are_excluded_from_hit_zones() {
        let settings = Settings::default();
        let mut draft_p1 = DraftState::from_settings(&settings, 0);
        draft_p1.countdown_on = false;
        let st1 = make_test_ui_state(1, draft_p1);
        assert!(hit_zones(&st1).iter().all(|(_, a)| *a != Action::Edit(ID_COUNTDOWN_EDIT)));

        let mut draft_p2 = DraftState::from_settings(&settings, 0);
        draft_p2.res_idx = 0; // Native
        let st2 = make_test_ui_state(2, draft_p2);
        let z2 = hit_zones(&st2);
        assert!(z2.iter().all(|(_, a)| *a != Action::Edit(ID_CUSTOM_W) && *a != Action::Edit(ID_CUSTOM_H)));

        let mut draft_p3 = DraftState::from_settings(&settings, 0);
        draft_p3.show_border = false;
        let st3 = make_test_ui_state(3, draft_p3);
        let z3 = hit_zones(&st3);
        assert!(z3.iter().all(|(_, a)| *a != Action::Toggle(ID_RECORD_BORDER) && *a != Action::Toggle(ID_RECORD_BAR)));
    }
}
