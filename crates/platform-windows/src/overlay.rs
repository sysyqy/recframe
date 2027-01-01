//! 录制边框与迷你 Tally 时间码：4 条独立超薄直角纯色窗口 + 1 个紧凑时间码药丸。
//!
//! 严格还原 Sony 相机/电影机「强调显示录制」的纯粹长方形红框：
//! - 4 条边通过持久 UpdateLayeredWindow 位图表面提交给 DWM，切窗时绝不触发 WM_PAINT 闪空；
//! - 覆盖层线程使用 MsgWaitForMultipleObjectsEx 即时响应 Win32 消息与控制命令；
//! - 仅当外部可见置顶窗口真正压到红框上方时，用 DeferWindowPos 原子抬升，消除定期重排闪烁；
//! - 默认用 SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE) 排除在成片之外；排除失败则自动隐藏。

use std::cell::Cell;
use std::ffi::c_void;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use recframe_core::log;
use windows::core::{BOOL, PCSTR, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, COLORREF, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject,
    DrawTextW, GetDC, ReleaseDC, SelectObject, SetBkMode, SetTextColor,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    DIB_RGB_COLORS, DT_CALCRECT, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_TOP, HDC, HFONT, HGDIOBJ,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, INFINITE};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetTopWindow, GetWindow,
    GetWindowLongW, GetWindowRect, IsWindowVisible, MsgWaitForMultipleObjectsEx, PeekMessageW,
    RegisterClassExW, SetWindowDisplayAffinity, SetWindowPos, ShowWindow, SystemParametersInfoW,
    TranslateMessage, UpdateLayeredWindow, EVENT_SYSTEM_FOREGROUND, GWL_EXSTYLE, GW_HWNDNEXT,
    HWND_NOTOPMOST, HWND_TOPMOST, MSG, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT,
    SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
    SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::ui;

const EDGE_CLASS: &str = "RECFrameEdge";
const BAR_CLASS: &str = "RECFrameBarOverlay";
const RAISE_CHECK_INTERVAL: Duration = Duration::from_millis(150);
const ESCALATE_COOLDOWN: Duration = Duration::from_millis(500);
const MAX_ZORDER_SCAN: usize = 512;

thread_local! {
    static FOREGROUND_DIRTY: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "system" fn foreground_hook_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    FOREGROUND_DIRTY.with(|f| f.set(true));
}

struct ForegroundHook(HWINEVENTHOOK);

impl ForegroundHook {
    fn install() -> Option<Self> {
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(foreground_hook_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        if hook.is_invalid() { None } else { Some(Self(hook)) }
    }
}

impl Drop for ForegroundHook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWinEvent(self.0);
        }
    }
}

/// Sony 电影机/α 系列纯正录制红。
const REC_COLOR: (u8, u8, u8) = (232, 36, 44);
const PAUSE_COLOR: (u8, u8, u8) = ui::PAUSE;
const COUNT_COLOR: (u8, u8, u8) = ui::COUNT;

/// 用于即时唤醒覆盖层消息循环的自动重置 Win32 事件。
struct WakeEvent(isize);

impl WakeEvent {
    fn new() -> Option<Self> {
        unsafe { CreateEventW(None, false, false, None).ok().map(|h| Self(h.0 as isize)) }
    }

    fn handle(&self) -> HANDLE {
        HANDLE(self.0 as *mut c_void)
    }

    fn signal(&self) {
        unsafe {
            let _ = SetEvent(self.handle());
        }
    }
}

impl Drop for WakeEvent {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle());
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayMode {
    Countdown(u32),
    Recording,
    Paused,
}

#[derive(Clone)]
pub struct ShowSpec {
    pub rect: RECT,
    pub mode: OverlayMode,
    pub start_stop: String,
    pub pause_resume: String,
    /// 不录进视频：用 WDA_EXCLUDEFROMCAPTURE 排除。
    pub exclude_border: bool,
    pub exclude_bar: bool,
    /// 边框粗细（逻辑像素），按 DPI 放大。
    pub border_px: f32,
}

enum OverlayCommand {
    Show(ShowSpec),
    Mode(OverlayMode),
    Hide,
}

/// 发给覆盖层线程的句柄；待机时阻塞等待事件与消息，0 CPU 占用。
pub struct Overlay {
    tx: Mutex<Sender<OverlayCommand>>,
    wake: Option<Arc<WakeEvent>>,
}

impl Overlay {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel();
        let wake = WakeEvent::new().map(Arc::new);
        let worker_wake = wake.clone();
        let _ = thread::Builder::new()
            .name("recframe-overlay".to_string())
            .spawn(move || run(rx, worker_wake));
        Self { tx: Mutex::new(tx), wake }
    }

    pub fn show(&self, spec: ShowSpec) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(OverlayCommand::Show(spec));
        }
        if let Some(wake) = self.wake.as_ref() {
            wake.signal();
        }
    }

    pub fn set_mode(&self, mode: OverlayMode) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(OverlayCommand::Mode(mode));
        }
        if let Some(wake) = self.wake.as_ref() {
            wake.signal();
        }
    }

    pub fn hide(&self) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(OverlayCommand::Hide);
        }
        if let Some(wake) = self.wake.as_ref() {
            wake.signal();
        }
    }
}

#[derive(Clone, Copy)]
struct Windows {
    /// 上、右、下、左 4 条独立直角红边窗口。
    edges: [HWND; 4],
    /// 右上角迷你 Tally 时间码窗口。
    bar: HWND,
}

pub(crate) struct Gdi {
    scale: f32,
    dc: HDC,
    bitmap: HGDIOBJ,
    old: HGDIOBJ,
    bits: *mut u32,
    width: i32,
    height: i32,
    font_bold: HFONT,
    font_mono: HFONT,
}

unsafe impl Send for Gdi {}

impl Gdi {
    pub(crate) unsafe fn new(scale: f32) -> Option<Self> {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let width = (240.0 * scale).round() as i32;
        let height = (44.0 * scale).round() as i32;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let old = SelectObject(dc, HGDIOBJ(bitmap.0));
        ReleaseDC(None, screen);
        ui::ensure_fonts_loaded();
        Some(Self {
            scale,
            dc,
            bitmap: HGDIOBJ(bitmap.0),
            old,
            bits: bits as *mut u32,
            width,
            height,
            font_bold: ui::make_font_face((scale * 96.0).round() as i32, 11.5, 600, ui::FONT_SERIF),
            font_mono: ui::make_font_face((scale * 96.0).round() as i32, 12.5, 600, ui::FONT_MONO),
        })
    }

    fn measure(&self, font: HFONT, text: &str) -> (i32, i32) {
        if text.is_empty() {
            return (0, 0);
        }
        unsafe {
            SelectObject(self.dc, HGDIOBJ(font.0));
            let mut buf: Vec<u16> = text.encode_utf16().collect();
            let mut rect = RECT::default();
            DrawTextW(self.dc, &mut buf, &mut rect, DT_LEFT | DT_TOP | DT_SINGLELINE | DT_NOPREFIX | DT_CALCRECT);
            (rect.right - rect.left, rect.bottom - rect.top)
        }
    }
}

impl Drop for Gdi {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteObject(HGDIOBJ(self.font_bold.0));
            let _ = DeleteObject(HGDIOBJ(self.font_mono.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

pub(crate) struct Canvas {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

impl Canvas {
    pub(crate) fn new(width: i32, height: i32) -> Self {
        Self { width, height, pixels: vec![0; (width.max(1) * height.max(1)) as usize] }
    }

    fn resize(&mut self, width: i32, height: i32) {
        self.width = width.max(1);
        self.height = height.max(1);
        self.pixels.clear();
        self.pixels.resize((self.width * self.height) as usize, 0);
    }

    fn clear(&mut self) {
        self.pixels.fill(0);
    }

    #[inline]
    fn blend(&mut self, index: usize, color: (u8, u8, u8), alpha: f32) {
        let a = alpha.clamp(0.0, 1.0);
        if a <= 0.001 {
            return;
        }
        let dst = self.pixels[index];
        let dr = ((dst >> 16) & 0xFF) as f32;
        let dg = ((dst >> 8) & 0xFF) as f32;
        let db = (dst & 0xFF) as f32;
        let da = ((dst >> 24) & 0xFF) as f32;
        let inv = 1.0 - a;
        let r = color.0 as f32 * a + dr * inv;
        let g = color.1 as f32 * a + dg * inv;
        let b = color.2 as f32 * a + db * inv;
        let oa = 255.0 * a + da * inv;
        self.pixels[index] = ((oa.round().clamp(0.0, 255.0) as u32) << 24)
            | ((r.round().clamp(0.0, 255.0) as u32) << 16)
            | ((g.round().clamp(0.0, 255.0) as u32) << 8)
            | b.round().clamp(0.0, 255.0) as u32;
    }
}

fn fill_round_rect(canvas: &mut Canvas, x: f32, y: f32, w: f32, h: f32, r: f32, color: (u8, u8, u8), alpha: f32) {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let x0 = (x.floor() as i32).max(0);
    let y0 = (y.floor() as i32).max(0);
    let x1 = ((x + w).ceil() as i32).min(canvas.width);
    let y1 = ((y + h).ceil() as i32).min(canvas.height);
    for py in y0..y1 {
        for px in x0..x1 {
            let sd = ui::sdf_round_rect(px as f32 + 0.5, py as f32 + 0.5, x, y, w, h, r);
            let coverage = (0.5 - sd).clamp(0.0, 1.0);
            if coverage > 0.0 {
                canvas.blend((py * canvas.width + px) as usize, color, alpha * coverage);
            }
        }
    }
}

fn stroke_round_rect(
    canvas: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    thickness: f32,
    color: (u8, u8, u8),
    alpha: f32,
) {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let x0 = ((x - 1.0).floor() as i32).max(0);
    let y0 = ((y - 1.0).floor() as i32).max(0);
    let x1 = ((x + w + 1.0).ceil() as i32).min(canvas.width);
    let y1 = ((y + h + 1.0).ceil() as i32).min(canvas.height);
    let inner_r = (r - thickness).max(0.0);
    for py in y0..y1 {
        let fy = py as f32 + 0.5;
        for px in x0..x1 {
            let fx = px as f32 + 0.5;
            let outer = ui::sdf_round_rect(fx, fy, x, y, w, h, r);
            let inner = ui::sdf_round_rect(
                fx,
                fy,
                x + thickness,
                y + thickness,
                (w - 2.0 * thickness).max(0.0),
                (h - 2.0 * thickness).max(0.0),
                inner_r,
            );
            let cov = ((0.5 - outer).clamp(0.0, 1.0) - (0.5 - inner).clamp(0.0, 1.0)).clamp(0.0, 1.0);
            if cov > 0.0 {
                canvas.blend((py * canvas.width + px) as usize, color, alpha * cov);
            }
        }
    }
}

fn fill_rect(canvas: &mut Canvas, x: i32, y: i32, w: i32, h: i32, color: (u8, u8, u8), alpha: f32) {
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + w).min(canvas.width);
    let y1 = (y + h).min(canvas.height);
    for py in y0..y1 {
        for px in x0..x1 {
            canvas.blend((py * canvas.width + px) as usize, color, alpha);
        }
    }
}

fn draw_text(
    canvas: &mut Canvas,
    gdi: &Gdi,
    font: HFONT,
    text: &str,
    x: i32,
    y: i32,
    color: (u8, u8, u8),
    alpha: f32,
) -> i32 {
    if text.is_empty() || alpha <= 0.0 {
        return 0;
    }
    unsafe {
        let (width, height) = gdi.measure(font, text);
        if width <= 0 || height <= 0 || width > gdi.width || height > gdi.height {
            return 0;
        }
        std::ptr::write_bytes(gdi.bits, 0, (gdi.width * gdi.height) as usize);
        SelectObject(gdi.dc, HGDIOBJ(font.0));
        SetBkMode(gdi.dc, TRANSPARENT);
        SetTextColor(gdi.dc, COLORREF(0x00FF_FFFF));
        let mut buf: Vec<u16> = text.encode_utf16().collect();
        let mut rect = RECT { left: 0, top: 0, right: gdi.width, bottom: gdi.height };
        DrawTextW(gdi.dc, &mut buf, &mut rect, DT_LEFT | DT_TOP | DT_SINGLELINE | DT_NOPREFIX);
        let stride = gdi.width as usize;
        for py in 0..height.min(gdi.height) {
            let dst_y = y + py;
            if dst_y < 0 || dst_y >= canvas.height {
                continue;
            }
            for px in 0..width.min(gdi.width) {
                let dst_x = x + px;
                if dst_x < 0 || dst_x >= canvas.width {
                    continue;
                }
                let value = *gdi.bits.add(py as usize * stride + px as usize);
                let coverage = ((value >> 16) & 0xFF) as f32 / 255.0;
                if coverage > 0.0 {
                    canvas.blend((dst_y * canvas.width + dst_x) as usize, color, alpha * coverage);
                }
            }
        }
        width
    }
}

struct LayeredSurface {
    dc: HDC,
    bitmap: HGDIOBJ,
    old: HGDIOBJ,
    bits: *mut u32,
    width: i32,
    height: i32,
}

impl LayeredSurface {
    fn new() -> Self {
        Self {
            dc: HDC::default(),
            bitmap: HGDIOBJ::default(),
            old: HGDIOBJ::default(),
            bits: std::ptr::null_mut(),
            width: 0,
            height: 0,
        }
    }

    unsafe fn release_bitmap(&mut self) {
        if !self.dc.0.is_null() && !self.bitmap.0.is_null() {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap);
            self.bitmap = HGDIOBJ::default();
            self.old = HGDIOBJ::default();
            self.bits = std::ptr::null_mut();
        }
    }

    unsafe fn ensure(&mut self, screen: HDC, width: i32, height: i32) -> bool {
        if self.dc.0.is_null() {
            self.dc = CreateCompatibleDC(Some(screen));
            if self.dc.0.is_null() {
                return false;
            }
        }
        if self.width != width || self.height != height || self.bits.is_null() {
            self.release_bitmap();
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(self.dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                return false;
            };
            if bits.is_null() {
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
                return false;
            }
            self.old = SelectObject(self.dc, HGDIOBJ(bitmap.0));
            self.bitmap = HGDIOBJ(bitmap.0);
            self.bits = bits as *mut u32;
            self.width = width;
            self.height = height;
        }
        true
    }

    fn present(&mut self, hwnd: HWND, dst_x: i32, dst_y: i32, canvas: &Canvas) {
        if canvas.width <= 0 || canvas.height <= 0 {
            return;
        }
        unsafe {
            let screen = GetDC(None);
            if self.ensure(screen, canvas.width, canvas.height) {
                std::ptr::copy_nonoverlapping(canvas.pixels.as_ptr(), self.bits, canvas.pixels.len());
                let dst = POINT { x: dst_x, y: dst_y };
                let size = SIZE { cx: canvas.width, cy: canvas.height };
                let src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: 1,
                };
                let _ = UpdateLayeredWindow(
                    hwnd,
                    Some(screen),
                    Some(&dst),
                    Some(&size),
                    Some(self.dc),
                    Some(&src),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
            }
            ReleaseDC(None, screen);
        }
    }
}

impl Drop for LayeredSurface {
    fn drop(&mut self) {
        unsafe {
            self.release_bitmap();
            if !self.dc.0.is_null() {
                let _ = DeleteDC(self.dc);
                self.dc = HDC::default();
            }
        }
    }
}

fn mode_color(mode: OverlayMode) -> (u8, u8, u8) {
    match mode {
        OverlayMode::Recording => REC_COLOR,
        OverlayMode::Paused => PAUSE_COLOR,
        OverlayMode::Countdown(_) => COUNT_COLOR,
    }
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

fn format_clock(elapsed: Duration) -> String {
    let total = elapsed.as_secs();
    if total >= 3600 {
        format!("{:02}:{:02}:{:02}", total / 3600, (total % 3600) / 60, total % 60)
    } else {
        format!("{:02}:{:02}", total / 60, total % 60)
    }
}

pub(crate) struct Visual {
    spec: ShowSpec,
    mode: OverlayMode,
    /// 可中断指数阻尼：progress 控制四边从中心向四角展开（0..=1）。
    progress: f32,
    target_progress: f32,
    alpha: f32,
    target_alpha: f32,
    color: (f32, f32, f32),
    target_color: (f32, f32, f32),
    exiting: bool,
    animated: bool,
    elapsed: Duration,
    last_tick: Instant,
    border_ok: bool,
    bar_ok: bool,
    last_second: u64,
    /// 进入动画是否已经播过一次；重播路径已删除，进入动画只随新会话淡入一次。
    intro_done: bool,
}

impl Visual {
    pub(crate) fn new(spec: ShowSpec) -> Self {
        let animated = !reduce_motion();
        let mode = spec.mode;
        let c = mode_color(mode);
        let cf = (c.0 as f32, c.1 as f32, c.2 as f32);
        Self {
            spec,
            mode,
            progress: 1.0,
            target_progress: 1.0,
            alpha: if animated { 0.0 } else { 1.0 },
            target_alpha: 1.0,
            color: cf,
            target_color: cf,
            exiting: false,
            animated,
            elapsed: Duration::ZERO,
            last_tick: Instant::now(),
            border_ok: true,
            bar_ok: true,
            last_second: u64::MAX,
            intro_done: !animated,
        }
    }

    fn interrupt_show(&mut self, spec: ShowSpec) {
        self.spec = spec;
        self.exiting = false;
        self.target_progress = 1.0;
        // 重新显示只做一次克制淡入；尺寸始终保持整屏，不缩回中心小方框。
        if self.animated && !self.intro_done {
            self.alpha = 0.0;
        }
        self.target_alpha = 1.0;
        self.set_mode(self.spec.mode);
    }

    fn set_mode(&mut self, mode: OverlayMode) {
        if self.exiting {
            return;
        }
        self.mode = mode;
        let c = mode_color(mode);
        self.target_color = (c.0 as f32, c.1 as f32, c.2 as f32);
        if !self.animated {
            self.color = self.target_color;
        }
    }

    fn begin_exit(&mut self) {
        self.exiting = true;
        self.target_progress = 0.0;
        self.target_alpha = 0.0;
    }

    fn tick(&mut self, dt: Duration) {
        if matches!(self.mode, OverlayMode::Recording) && !self.exiting {
            self.elapsed += dt;
        }
        if !self.animated {
            self.progress = self.target_progress;
            self.alpha = self.target_alpha;
            self.color = self.target_color;
            return;
        }
        let secs = dt.as_secs_f32();
        // 进场约 150ms 瞬亮，停录约 280ms 利落收束，兼顾跟手感与克制节奏。
        let kp = if self.exiting { 12.0 } else { 20.0 };
        let fp = 1.0 - (-kp * secs).exp();
        let fc = 1.0 - (-15.0 * secs).exp();
        self.progress += (self.target_progress - self.progress) * fp;
        self.alpha += (self.target_alpha - self.alpha) * fp;
        self.color.0 += (self.target_color.0 - self.color.0) * fc;
        self.color.1 += (self.target_color.1 - self.color.1) * fc;
        self.color.2 += (self.target_color.2 - self.color.2) * fc;
        if (self.target_progress - self.progress).abs() < 0.002 {
            self.progress = self.target_progress;
        }
        if (self.target_alpha - self.alpha).abs() < 0.002 {
            self.alpha = self.target_alpha;
            self.intro_done = true;
        }
    }

    fn color_u8(&self) -> (u8, u8, u8) {
        (
            self.color.0.round().clamp(0.0, 255.0) as u8,
            self.color.1.round().clamp(0.0, 255.0) as u8,
            self.color.2.round().clamp(0.0, 255.0) as u8,
        )
    }

    fn is_transitioning(&self) -> bool {
        (self.target_progress - self.progress).abs() > 0.002
            || (self.target_alpha - self.alpha).abs() > 0.002
            || (self.target_color.0 - self.color.0).abs() > 0.8
            || (self.target_color.1 - self.color.1).abs() > 0.8
            || (self.target_color.2 - self.color.2).abs() > 0.8
    }

    fn finished(&self) -> bool {
        self.exiting && (self.alpha <= 0.02 || self.progress <= 0.02)
    }
}

fn rects_overlap(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

fn fill_solid_premul(canvas: &mut Canvas, width: i32, height: i32, color: (u8, u8, u8), alpha: f32) {
    let w = width.max(1);
    let h = height.max(1);
    let au = (alpha.clamp(0.0, 1.0) * 245.0).round().clamp(0.0, 255.0) as u32;
    let factor = au as f32 / 255.0;
    let r = (color.0 as f32 * factor).round().clamp(0.0, 255.0) as u32;
    let g = (color.1 as f32 * factor).round().clamp(0.0, 255.0) as u32;
    let b = (color.2 as f32 * factor).round().clamp(0.0, 255.0) as u32;
    let px = (au << 24) | (r << 16) | (g << 8) | b;
    canvas.resize(w, h);
    canvas.pixels.fill(px);
}

fn edge_visual_changed(
    last_progress: f32,
    last_alpha: f32,
    last_color: (u8, u8, u8),
    last_rect: Option<RECT>,
    progress: f32,
    alpha: f32,
    color: (u8, u8, u8),
    rect: RECT,
) -> bool {
    last_progress.is_nan()
        || (progress - last_progress).abs() > 0.002
        || (alpha - last_alpha).abs() > 0.004
        || color != last_color
        || last_rect != Some(rect)
}

fn update_edges(
    w: Windows,
    edge_surfaces: &mut [LayeredSurface; 4],
    edge_canvas: &mut Canvas,
    rect: &RECT,
    progress: f32,
    alpha: f32,
    color: (u8, u8, u8),
    scale: f32,
    border_px: f32,
) {
    let total_w = (rect.right - rect.left).max(4);
    let total_h = (rect.bottom - rect.top).max(4);
    let p = progress.clamp(0.0, 1.0);
    let t = ((border_px.max(1.0) * scale) * (0.55 + 0.45 * p)).round().clamp(2.0, 14.0) as i32;

    // 0=上边，1=右边，2=下边，3=左边（严格直角长方形纯色边，经由 UpdateLayeredWindow 原子提交给 DWM）。
    fill_solid_premul(edge_canvas, total_w, t, color, alpha);
    edge_surfaces[0].present(w.edges[0], rect.left, rect.top, edge_canvas);
    edge_surfaces[2].present(w.edges[2], rect.left, rect.bottom - t, edge_canvas);

    fill_solid_premul(edge_canvas, t, total_h, color, alpha);
    edge_surfaces[1].present(w.edges[1], rect.right - t, rect.top, edge_canvas);
    edge_surfaces[3].present(w.edges[3], rect.left, rect.top, edge_canvas);
}

fn window_band(hwnd: HWND) -> Option<u32> {
    type GetWindowBandFn = unsafe extern "system" fn(HWND, *mut u32) -> i32;
    static FN: OnceLock<Option<GetWindowBandFn>> = OnceLock::new();
    let func = (*FN.get_or_init(|| unsafe {
        let name = wide("user32.dll");
        let hmod = GetModuleHandleW(PCWSTR(name.as_ptr())).ok()?;
        let proc = GetProcAddress(hmod, PCSTR(b"GetWindowBand\0".as_ptr()))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, GetWindowBandFn>(proc))
    }))?;
    let mut band = 0u32;
    let ok = unsafe { func(hwnd, &mut band) };
    if ok != 0 && band != 0 { Some(band) } else { None }
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
    }
}

#[cfg(test)]
struct ZEntry {
    own_index: Option<usize>,
    visible: bool,
    cloaked: bool,
    band: Option<u32>,
    rect: RECT,
}

#[cfg(test)]
fn check_top_down_occlusion(
    active_rects: &[RECT],
    active_flags_ok: bool,
    our_band: Option<u32>,
    z_entries: &[ZEntry],
) -> bool {
    if active_rects.is_empty() {
        return false;
    }
    if !active_flags_ok {
        return true;
    }
    let mut remaining: u8 = (1u8 << active_rects.len()) - 1;
    for entry in z_entries {
        if let Some(idx) = entry.own_index {
            remaining &= !(1u8 << idx);
            if remaining == 0 {
                return false;
            }
            continue;
        }
        if !entry.visible || entry.cloaked {
            continue;
        }
        if let (Some(eb), Some(ob)) = (entry.band, our_band) {
            if eb > ob {
                continue;
            }
        }
        if entry.rect.right <= entry.rect.left || entry.rect.bottom <= entry.rect.top {
            continue;
        }
        for (i, tr) in active_rects.iter().enumerate() {
            if (remaining & (1u8 << i)) != 0 && rects_overlap(tr, &entry.rect) {
                return true;
            }
        }
    }
    remaining != 0
}

fn is_own_window(w: Windows, hwnd: HWND) -> bool {
    hwnd == w.bar || w.edges.iter().any(|e| *e == hwnd)
}

/// 自顶向下扫描桌面 Z 序，检查是否有外部可见且同频带窗口压住任意一条红边或时间码。
/// 忽略已隐藏/cloaked 窗口与无法超越的更高系统频带（如开始菜单、锁屏）。
fn needs_raise(w: Windows, border_ok: bool, bar_visible: bool) -> bool {
    let mut active: Vec<(HWND, RECT)> = Vec::with_capacity(5);
    if border_ok {
        for edge in &w.edges {
            let mut r = RECT::default();
            if unsafe { GetWindowRect(*edge, &mut r) }.is_ok() {
                active.push((*edge, r));
            }
        }
    }
    if bar_visible {
        let mut r = RECT::default();
        if unsafe { GetWindowRect(w.bar, &mut r) }.is_ok() {
            active.push((w.bar, r));
        }
    }
    if active.is_empty() {
        return false;
    }
    for (h, _) in &active {
        unsafe {
            if !IsWindowVisible(*h).as_bool() {
                return true;
            }
            let ex = GetWindowLongW(*h, GWL_EXSTYLE) as u32;
            if ex & WS_EX_TOPMOST.0 == 0 {
                return true;
            }
        }
    }
    let our_band = window_band(active[0].0);
    let mut remaining: u8 = (1u8 << active.len()) - 1;
    unsafe {
        let mut cur = GetTopWindow(None).ok();
        let mut scanned = 0usize;
        while let Some(h) = cur {
            if h.0.is_null() || scanned >= MAX_ZORDER_SCAN {
                break;
            }
            scanned += 1;
            if let Some(idx) = active.iter().position(|(ah, _)| *ah == h) {
                remaining &= !(1u8 << idx);
                if remaining == 0 {
                    return false;
                }
            } else if !is_own_window(w, h) && IsWindowVisible(h).as_bool() && !is_cloaked(h) {
                let band_ok = match (window_band(h), our_band) {
                    (Some(eb), Some(ob)) => eb <= ob,
                    _ => true,
                };
                if band_ok {
                    let mut ext = RECT::default();
                    if GetWindowRect(h, &mut ext).is_ok() && ext.right > ext.left && ext.bottom > ext.top {
                        for (i, (_, tr)) in active.iter().enumerate() {
                            if (remaining & (1u8 << i)) != 0 && rects_overlap(tr, &ext) {
                                return true;
                            }
                        }
                    }
                }
            }
            cur = GetWindow(h, GW_HWNDNEXT).ok();
        }
    }
    remaining != 0
}

/// 确认被外部窗口压住时，逐个抬升至置顶层；若普通置顶仍未压过同频带窗口（如任务栏或全屏截图遮罩），
/// 再执行一次 NOTOPMOST -> TOPMOST 重排抢回顶层。返回是否执行了升级重排。
fn raise_overlay(w: Windows, border_ok: bool, bar_visible: bool, allow_escalate: bool) -> bool {
    if !needs_raise(w, border_ok, bar_visible) {
        return false;
    }
    let mut active: Vec<HWND> = Vec::with_capacity(5);
    if border_ok {
        active.extend_from_slice(&w.edges);
    }
    if bar_visible {
        active.push(w.bar);
    }
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
    unsafe {
        for &hwnd in &active {
            if !IsWindowVisible(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        }
        if allow_escalate && needs_raise(w, border_ok, bar_visible) {
            for &hwnd in &active {
                let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            }
            return true;
        }
    }
    false
}

fn hide_edges(w: Windows) {
    unsafe {
        for edge in &w.edges {
            let _ = ShowWindow(*edge, SW_HIDE);
        }
    }
}

fn show_edges(w: Windows) {
    unsafe {
        for edge in &w.edges {
            let _ = ShowWindow(*edge, SW_SHOWNOACTIVATE);
        }
    }
}

fn pump_messages() {
    let mut pump = MSG::default();
    unsafe {
        while PeekMessageW(&mut pump, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&pump);
            DispatchMessageW(&pump);
        }
    }
}

fn wait_for_event_or_message(wake: Option<&WakeEvent>, timeout_ms: u32) {
    unsafe {
        if let Some(wake) = wake {
            let handles = [wake.handle()];
            let _ = MsgWaitForMultipleObjectsEx(Some(&handles), timeout_ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        } else {
            let _ = MsgWaitForMultipleObjectsEx(None, timeout_ms.min(16), QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
    }
}

fn run(rx: Receiver<OverlayCommand>, wake: Option<Arc<WakeEvent>>) {
    let mut windows: Option<Windows> = None;
    let mut visual: Option<Visual> = None;
    let mut bar_canvas = Canvas::new(1, 1);
    let mut bar_surface = LayeredSurface::new();
    let mut edge_canvas = Canvas::new(1, 1);
    let mut edge_surfaces = [
        LayeredSurface::new(),
        LayeredSurface::new(),
        LayeredSurface::new(),
        LayeredSurface::new(),
    ];
    let mut gdi: Option<Gdi> = None;
    let mut last_progress = f32::NAN;
    let mut last_alpha = f32::NAN;
    let mut last_color = (0u8, 0u8, 0u8);
    let mut last_rect: Option<RECT> = None;
    let mut last_raise = Instant::now();
    let mut last_escalate = Instant::now() - ESCALATE_COOLDOWN;
    let mut fg_hook: Option<ForegroundHook> = None;
    let mut bar_shown = false;

    loop {
        pump_messages();
        let mut disconnected = false;
        loop {
            match rx.try_recv() {
                Ok(command) => {
                    if !handle_command(
                        command,
                        &mut windows,
                        &mut visual,
                        &mut gdi,
                        &mut edge_surfaces,
                        &mut edge_canvas,
                        &mut last_progress,
                        &mut last_alpha,
                        &mut last_rect,
                        &mut bar_shown,
                    ) {
                        return;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            return;
        }
        if visual.is_none() {
            fg_hook = None;
            wait_for_event_or_message(wake.as_deref(), INFINITE);
            continue;
        }
        if fg_hook.is_none() {
            fg_hook = ForegroundHook::install();
        }

        let Some(state) = visual.as_mut() else {
            continue;
        };
        let now = Instant::now();
        let dt = now.saturating_duration_since(state.last_tick).min(Duration::from_millis(80));
        state.last_tick = now;
        state.tick(dt);

        if state.finished() {
            fg_hook = None;
            if let Some(w) = windows.take() {
                unsafe {
                    for edge in w.edges {
                        let _ = DestroyWindow(edge);
                    }
                    let _ = DestroyWindow(w.bar);
                }
            }
            visual = None;
            gdi = None;
            bar_surface = LayeredSurface::new();
            bar_canvas = Canvas::new(1, 1);
            edge_surfaces = [
                LayeredSurface::new(),
                LayeredSurface::new(),
                LayeredSurface::new(),
                LayeredSurface::new(),
            ];
            edge_canvas = Canvas::new(1, 1);
            bar_shown = false;
            last_progress = f32::NAN;
            last_alpha = f32::NAN;
            last_rect = None;
            continue;
        }
        let Some(w) = windows.as_ref() else {
            wait_for_event_or_message(wake.as_deref(), 16);
            continue;
        };
        let fg_changed = FOREGROUND_DIRTY.with(|f| f.replace(false));
        if fg_changed || now.duration_since(last_raise) >= RAISE_CHECK_INTERVAL {
            let allow_escalate = now.duration_since(last_escalate) >= ESCALATE_COOLDOWN;
            if raise_overlay(*w, state.border_ok, state.bar_ok && bar_shown, allow_escalate) {
                last_escalate = now;
            }
            last_raise = now;
        }
        let scale = dpi_scale(*w);
        if gdi.as_ref().map(|g| (g.scale - scale).abs() > 0.05).unwrap_or(true) {
            gdi = unsafe { Gdi::new(scale) };
        }
        let Some(gdi_ref) = gdi.as_ref() else {
            wait_for_event_or_message(wake.as_deref(), 16);
            continue;
        };

        let color = state.color_u8();
        let alpha = state.alpha;
        let progress = state.progress;
        let rect = state.spec.rect;

        let edge_changed = edge_visual_changed(last_progress, last_alpha, last_color, last_rect, progress, alpha, color, rect);
        if state.border_ok && edge_changed {
            update_edges(*w, &mut edge_surfaces, &mut edge_canvas, &rect, progress, alpha, color, scale, state.spec.border_px);
            last_progress = progress;
            last_alpha = alpha;
            last_color = color;
            last_rect = Some(rect);
        }

        if state.bar_ok {
            let second = state.elapsed.as_secs();
            let pulse = matches!(state.mode, OverlayMode::Recording) && state.animated;
            let need_bar = edge_changed || pulse || second != state.last_second || state.last_second == u64::MAX;
            if need_bar {
                render_bar(&mut bar_canvas, gdi_ref, state, scale, alpha, color);
                let (bar_x, bar_y) = bar_position(&state.spec, bar_canvas.width, bar_canvas.height, scale);
                bar_surface.present(w.bar, bar_x, bar_y, &bar_canvas);
                state.last_second = second;
                if !bar_shown {
                    unsafe {
                        let _ = ShowWindow(w.bar, SW_SHOWNOACTIVATE);
                    }
                    bar_shown = true;
                    if raise_overlay(*w, state.border_ok, true, true) {
                        last_escalate = now;
                    }
                    last_raise = now;
                }
            }
        } else if bar_shown {
            unsafe {
                let _ = ShowWindow(w.bar, SW_HIDE);
            }
            bar_shown = false;
        }

        let wait_ms = if state.is_transitioning() || state.exiting {
            16
        } else if matches!(state.mode, OverlayMode::Recording) && state.animated {
            75
        } else {
            150
        };
        wait_for_event_or_message(wake.as_deref(), wait_ms);
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_command(
    command: OverlayCommand,
    windows: &mut Option<Windows>,
    visual: &mut Option<Visual>,
    gdi: &mut Option<Gdi>,
    edge_surfaces: &mut [LayeredSurface; 4],
    edge_canvas: &mut Canvas,
    last_progress: &mut f32,
    last_alpha: &mut f32,
    last_rect: &mut Option<RECT>,
    bar_shown: &mut bool,
) -> bool {
    match command {
        OverlayCommand::Show(spec) => {
            let w = ensure_windows(windows);
            let Some(w) = w else { return true };
            let scale = dpi_scale(w);
            if gdi.as_ref().map(|g| (g.scale - scale).abs() > 0.05).unwrap_or(true) {
                *gdi = unsafe { Gdi::new(scale) };
            }
            *last_progress = f32::NAN;
            *last_alpha = f32::NAN;
            *last_rect = None;

            let mut state = match visual.take() {
                Some(mut existing) => {
                    existing.interrupt_show(spec);
                    existing
                }
                None => Visual::new(spec),
            };
            let mut edges_ok = true;
            for (idx, edge) in w.edges.iter().enumerate() {
                let ok = apply_affinity(*edge, state.spec.exclude_border, if idx == 0 { "录制边框" } else { "边框边" });
                if !ok {
                    edges_ok = false;
                }
            }
            state.border_ok = edges_ok;
            state.bar_ok = apply_affinity(w.bar, state.spec.exclude_bar, "时间码");
            let pre_color = mode_color(state.mode);
            // 先通过 UpdateLayeredWindow 把四条边定位到最终几何并压到零透明度，再显示，避免首帧闪烁。
            update_edges(w, edge_surfaces, edge_canvas, &state.spec.rect, 1.0, state.alpha, pre_color, scale, state.spec.border_px);
            if state.border_ok {
                show_edges(w);
                raise_overlay(w, true, false, true);
                FOREGROUND_DIRTY.with(|f| f.set(false));
            } else {
                hide_edges(w);
            }
            // 时间码窗口等第一帧 UpdateLayeredWindow 成功后再显示，避免未初始化首帧闪现；同步重置 bar_shown 防止快速重录丢失计时。
            unsafe {
                let _ = ShowWindow(w.bar, SW_HIDE);
            }
            *bar_shown = false;
            *visual = Some(state);
        }
        OverlayCommand::Mode(mode) => {
            if let Some(state) = visual.as_mut() {
                state.exiting = false;
                state.target_progress = 1.0;
                state.target_alpha = 1.0;
                state.set_mode(mode);
            }
        }
        OverlayCommand::Hide => {
            if let Some(state) = visual.as_mut() {
                state.begin_exit();
            }
        }
    }
    true
}

fn ensure_windows(windows: &mut Option<Windows>) -> Option<Windows> {
    if let Some(existing) = windows.as_ref() {
        return Some(*existing);
    }
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        let edge_class = wide(EDGE_CLASS);
        let bar_class = wide(BAR_CLASS);
        let edge_wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(edge_proc),
            hInstance: HINSTANCE(module.0),
            lpszClassName: PCWSTR(edge_class.as_ptr()),
            ..Default::default()
        };
        let bar_wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(overlay_proc),
            hInstance: HINSTANCE(module.0),
            lpszClassName: PCWSTR(bar_class.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassExW(&edge_wc);
        let _ = RegisterClassExW(&bar_wc);
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;

        let make = |class: &[u16], title: &str| -> Option<HWND> {
            let title = wide(title);
            CreateWindowExW(
                ex,
                PCWSTR(class.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(HINSTANCE(module.0)),
                None,
            )
            .ok()
        };
        let e0 = make(&edge_class, "RECFrameEdgeT")?;
        let e1 = make(&edge_class, "RECFrameEdgeR")?;
        let e2 = make(&edge_class, "RECFrameEdgeB")?;
        let e3 = make(&edge_class, "RECFrameEdgeL")?;
        let bar = make(&bar_class, "RECFrameBar")?;
        let w = Windows { edges: [e0, e1, e2, e3], bar };
        *windows = Some(w);
        Some(w)
    }
}

fn dpi_scale(windows: Windows) -> f32 {
    let dpi = unsafe { GetDpiForWindow(windows.bar) };
    if dpi >= 96 {
        dpi as f32 / 96.0
    } else {
        1.0
    }
}

fn apply_affinity(hwnd: HWND, exclude: bool, label: &str) -> bool {
    let affinity = if exclude { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    match unsafe { SetWindowDisplayAffinity(hwnd, affinity) } {
        Ok(()) => {
            if exclude && label != "边框边" {
                log::info(format!("{label}已设置从采集中排除"));
            }
            true
        }
        Err(err) => {
            if exclude {
                if label != "边框边" {
                    log::error(format!("{label}无法设置从采集中排除，已隐藏：{err}"));
                }
                false
            } else {
                true
            }
        }
    }
}

pub(crate) fn render_bar(
    canvas: &mut Canvas,
    gdi: &Gdi,
    state: &Visual,
    scale: f32,
    alpha: f32,
    color: (u8, u8, u8),
) {
    let s = scale.max(1.0);
    let (label, value) = match state.mode {
        OverlayMode::Recording => ("REC", format_clock(state.elapsed)),
        OverlayMode::Paused => ("PAUSED", format_clock(state.elapsed)),
        OverlayMode::Countdown(seconds) => ("REC IN", format!("{seconds}")),
    };

    let pad = (12.0 * s).round() as i32;
    let gap = (8.0 * s).round() as i32;
    let dot = (7.0 * s).round() as i32;

    let (label_w, label_h) = gdi.measure(gdi.font_bold, label);
    let (val_w, val_h) = gdi.measure(gdi.font_mono, &value);
    let div_gap = (8.0 * s).round() as i32;
    let height = (24.0 * s).round() as i32;
    let width = pad + dot + gap + label_w + div_gap + 1 + div_gap + val_w + pad;

    canvas.resize(width, height);
    canvas.clear();

    fill_round_rect(canvas, 0.0, 0.0, width as f32, height as f32, height as f32 * 0.5, (14, 16, 20), 0.90 * alpha);
    stroke_round_rect(
        canvas,
        0.5,
        0.5,
        width as f32 - 1.0,
        height as f32 - 1.0,
        height as f32 * 0.5 - 0.5,
        1.0 * s,
        (255, 255, 255),
        0.16 * alpha,
    );

    let cy = height as f32 * 0.5;
    let dot_alpha = if matches!(state.mode, OverlayMode::Recording) && state.animated {
        let t = (state.elapsed.as_secs_f32() * 1.6).sin() * 0.5 + 0.5;
        0.48 + 0.52 * t
    } else {
        1.0
    };
    fill_round_rect(
        canvas,
        pad as f32,
        cy - dot as f32 * 0.5,
        dot as f32,
        dot as f32,
        dot as f32 * 0.5,
        color,
        alpha * dot_alpha,
    );

    let mut x = pad + dot + gap;
    draw_text(canvas, gdi, gdi.font_bold, label, x, (height - label_h) / 2, (250, 250, 252), alpha);
    x += label_w + div_gap;
    let div_h = (11.0 * s).round() as i32;
    fill_rect(canvas, x, (height - div_h) / 2, 1, div_h, (255, 255, 255), 0.18 * alpha);
    x += 1 + div_gap;
    draw_text(canvas, gdi, gdi.font_mono, &value, x, (height - val_h) / 2, (250, 250, 252), 0.96 * alpha);
}

fn bar_position(spec: &ShowSpec, bar_w: i32, bar_h: i32, scale: f32) -> (i32, i32) {
    let inset = (14.0 * scale).round() as i32;
    let rect_w = spec.rect.right - spec.rect.left;
    let x = if rect_w > bar_w + inset * 2 {
        spec.rect.right - bar_w - inset
    } else {
        spec.rect.left + ((rect_w - bar_w) / 2).max(4)
    };
    let y = (spec.rect.top + inset).min((spec.rect.bottom - bar_h - 4).max(spec.rect.top + 4));
    (x, y)
}

unsafe extern "system" fn edge_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == windows::Win32::UI::WindowsAndMessaging::WM_ERASEBKGND {
        return LRESULT(1);
    }
    DefWindowProcW(hwnd, message, wparam, lparam)
}

unsafe extern "system" fn overlay_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == windows::Win32::UI::WindowsAndMessaging::WM_ERASEBKGND {
        return LRESULT(1);
    }
    DefWindowProcW(hwnd, message, wparam, lparam)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod overlay_tests {
    use super::*;

    fn test_spec() -> ShowSpec {
        ShowSpec {
            rect: RECT { left: 0, top: 0, right: 1920, bottom: 1080 },
            mode: OverlayMode::Recording,
            start_stop: String::new(),
            pause_resume: String::new(),
            exclude_border: true,
            exclude_bar: true,
            border_px: 3.5,
        }
    }

    #[test]
    fn intro_plays_once_and_mode_does_not_restart() {
        let mut v = Visual::new(test_spec());
        let alpha_before = v.alpha;
        // 暂停/继续/切状态不重置透明度，也不重新进入动画。
        v.set_mode(OverlayMode::Paused);
        assert_eq!(v.alpha, alpha_before);
        for _ in 0..200 {
            v.tick(Duration::from_millis(16));
        }
        assert!(v.intro_done);
        assert!((v.alpha - 1.0).abs() < 0.002);
        // 进入动画完成后，再次显示不再淡入。
        v.interrupt_show(test_spec());
        assert!((v.alpha - 1.0).abs() < 0.002);
    }

    #[test]
    fn fresh_visual_keeps_full_screen_geometry() {
        let v = Visual::new(test_spec());
        assert_eq!(v.progress, 1.0);
        assert_eq!(v.target_progress, 1.0);
    }

    #[test]
    fn edge_steady_state_skips_redundant_updates() {
        let r = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        assert!(edge_visual_changed(f32::NAN, f32::NAN, REC_COLOR, None, 1.0, 1.0, REC_COLOR, r));
        assert!(!edge_visual_changed(1.0, 1.0, REC_COLOR, Some(r), 1.0, 1.0, REC_COLOR, r));
        assert!(edge_visual_changed(1.0, 1.0, REC_COLOR, Some(r), 1.0, 1.0, PAUSE_COLOR, r));
        let r2 = RECT { left: 10, top: 10, right: 1290, bottom: 730 };
        assert!(edge_visual_changed(1.0, 1.0, REC_COLOR, Some(r), 1.0, 1.0, REC_COLOR, r2));
    }

    #[test]
    fn occlusion_detects_taskbar_between_top_and_bottom_edges() {
        let edges = [
            RECT { left: 0, top: 0, right: 1920, bottom: 4 },
            RECT { left: 1916, top: 0, right: 1920, bottom: 1080 },
            RECT { left: 0, top: 1076, right: 1920, bottom: 1080 },
            RECT { left: 0, top: 0, right: 4, bottom: 1080 },
        ];
        let taskbar = RECT { left: 0, top: 1032, right: 1920, bottom: 1080 };
        let z = [
            ZEntry { own_index: Some(0), visible: true, cloaked: false, band: Some(1), rect: edges[0] },
            ZEntry { own_index: None, visible: true, cloaked: false, band: Some(1), rect: taskbar },
            ZEntry { own_index: Some(1), visible: true, cloaked: false, band: Some(1), rect: edges[1] },
            ZEntry { own_index: Some(2), visible: true, cloaked: false, band: Some(1), rect: edges[2] },
            ZEntry { own_index: Some(3), visible: true, cloaked: false, band: Some(1), rect: edges[3] },
        ];
        assert!(check_top_down_occlusion(&edges, true, Some(1), &z));
    }

    #[test]
    fn occlusion_ignores_cloaked_and_higher_band_windows() {
        let edges = [
            RECT { left: 0, top: 0, right: 1920, bottom: 4 },
            RECT { left: 0, top: 1076, right: 1920, bottom: 1080 },
        ];
        let cloaked = RECT { left: 0, top: 0, right: 1, bottom: 1 };
        let start_menu = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let z_clear = [
            ZEntry { own_index: None, visible: true, cloaked: true, band: Some(1), rect: cloaked },
            ZEntry { own_index: None, visible: true, cloaked: false, band: Some(16), rect: start_menu },
            ZEntry { own_index: Some(0), visible: true, cloaked: false, band: Some(1), rect: edges[0] },
            ZEntry { own_index: Some(1), visible: true, cloaked: false, band: Some(1), rect: edges[1] },
        ];
        assert!(!check_top_down_occlusion(&edges, true, Some(1), &z_clear));
        assert!(check_top_down_occlusion(&edges, false, Some(1), &z_clear));

        let z_manggo = [
            ZEntry { own_index: None, visible: true, cloaked: false, band: Some(1), rect: start_menu },
            ZEntry { own_index: Some(0), visible: true, cloaked: false, band: Some(1), rect: edges[0] },
            ZEntry { own_index: Some(1), visible: true, cloaked: false, band: Some(1), rect: edges[1] },
        ];
        assert!(check_top_down_occlusion(&edges, true, Some(1), &z_manggo));
    }

    #[test]
    fn win32_raise_overlay_beats_taskbar_and_fullscreen_topmost() {
        let mut windows: Option<Windows> = None;
        let Some(w) = ensure_windows(&mut windows) else {
            return;
        };
        let mut edge_surfaces = [
            LayeredSurface::new(),
            LayeredSurface::new(),
            LayeredSurface::new(),
            LayeredSurface::new(),
        ];
        let mut edge_canvas = Canvas::new(1, 1);
        let rect = crate::targets::monitor_by_index(0)
            .map(|m| m.rect)
            .unwrap_or(RECT { left: 0, top: 0, right: 1920, bottom: 1080 });

        update_edges(w, &mut edge_surfaces, &mut edge_canvas, &rect, 1.0, 0.0, REC_COLOR, 1.0, 3.0);
        show_edges(w);
        raise_overlay(w, true, false, true);
        assert!(!needs_raise(w, true, false), "红框应位于任务栏与普通置顶窗口之上");

        let mock = unsafe {
            let module = GetModuleHandleW(None).unwrap();
            let class = wide(EDGE_CLASS);
            let title = wide("RECFrameMockOverlay");
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            CreateWindowExW(
                ex,
                PCWSTR(class.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                rect.left,
                rect.top,
                (rect.right - rect.left).max(1),
                (rect.bottom - rect.top).max(1),
                None,
                None,
                Some(HINSTANCE(module.0)),
                None,
            )
            .unwrap()
        };
        let mut mock_surface = LayeredSurface::new();
        let mut mock_canvas = Canvas::new(1, 1);
        fill_solid_premul(&mut mock_canvas, (rect.right - rect.left).max(1), (rect.bottom - rect.top).max(1), (0, 0, 0), 0.0);
        mock_surface.present(mock, rect.left, rect.top, &mock_canvas);
        unsafe {
            let _ = ShowWindow(mock, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                mock,
                Some(HWND_TOPMOST),
                rect.left,
                rect.top,
                (rect.right - rect.left).max(1),
                (rect.bottom - rect.top).max(1),
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }

        assert!(needs_raise(w, true, false), "新建全屏置顶遮罩应被检测为遮挡红框");
        raise_overlay(w, true, false, true);
        assert!(!needs_raise(w, true, false), "抬升后红框应重新压在全屏置顶遮罩之上");

        unsafe {
            let _ = DestroyWindow(mock);
            for edge in w.edges {
                let _ = DestroyWindow(edge);
            }
            let _ = DestroyWindow(w.bar);
        }
    }
}
