//! 录制边框与迷你 Tally 时间码：4 条独立超薄直角纯色窗口 + 1 个紧凑时间码药丸。
//!
//! 严格还原 Sony 相机/电影机「强调显示录制」的纯粹长方形红框：
//! - 4 条边通过 SetWindowPos + SetLayeredWindowAttributes 绘制，0 全屏像素缓冲（省 99.9%+ 内存）；
//! - 展开、暂停变色、收束全部使用可实时打断的指数阻尼动画，任意时刻按热键都会从当前状态平滑转向；
//! - 默认用 SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE) 排除在成片之外；排除失败则自动隐藏。

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use recframe_core::log;
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateCompatibleDC, CreateDIBSection, CreateSolidBrush, DeleteDC, DeleteObject,
    DrawTextW, EndPaint, FillRect, GetDC, InvalidateRect, ReleaseDC, SelectObject, SetBkMode, SetTextColor,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    DIB_RGB_COLORS, DT_CALCRECT, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_TOP, HDC, HFONT, HGDIOBJ,
    PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW, RegisterClassExW, SetLayeredWindowAttributes,
    SetWindowDisplayAffinity, SetWindowPos, ShowWindow, SystemParametersInfoW, TranslateMessage,
    UpdateLayeredWindow, HWND_TOPMOST, LWA_ALPHA, MSG, PM_REMOVE, SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WDA_EXCLUDEFROMCAPTURE,
    WDA_NONE, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::ui;

const EDGE_CLASS: &str = "RECFrameEdge";
const BAR_CLASS: &str = "RECFrameBarOverlay";

/// Sony 电影机/α 系列纯正录制红。
const REC_COLOR: (u8, u8, u8) = (232, 36, 44);
const PAUSE_COLOR: (u8, u8, u8) = ui::PAUSE;
const COUNT_COLOR: (u8, u8, u8) = ui::COUNT;

/// 4 条直角边共享的当前 COLORREF（BGR），仅在颜色变化时原子更新并触发重绘。
static EDGE_COLORREF: AtomicU32 = AtomicU32::new(rgb_to_colorref(REC_COLOR));

const fn rgb_to_colorref(c: (u8, u8, u8)) -> u32 {
    ((c.2 as u32) << 16) | ((c.1 as u32) << 8) | (c.0 as u32)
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

/// 发给覆盖层线程的句柄；待机时阻塞等待，0 CPU 占用。
pub struct Overlay {
    tx: Mutex<Sender<OverlayCommand>>,
}

impl Overlay {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("recframe-overlay".to_string())
            .spawn(move || run(rx));
        Self { tx: Mutex::new(tx) }
    }

    pub fn show(&self, spec: ShowSpec) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(OverlayCommand::Show(spec));
        }
    }

    pub fn set_mode(&self, mode: OverlayMode) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(OverlayCommand::Mode(mode));
        }
    }

    pub fn hide(&self) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(OverlayCommand::Hide);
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

fn update_edges(w: Windows, rect: &RECT, progress: f32, alpha: f32, color: (u8, u8, u8), scale: f32, border_px: f32) {
    let total_w = (rect.right - rect.left).max(4);
    let total_h = (rect.bottom - rect.top).max(4);
    let p = progress.clamp(0.0, 1.0);
    let t = ((border_px.max(1.0) * scale) * (0.55 + 0.45 * p)).round().clamp(2.0, 14.0) as i32;
    // 几何始终是整屏边框：进入动画只动透明度和厚度，四边不再向中心缩成小方框。
    let cur_w = total_w;
    let cur_h = total_h;
    let off_x = 0;
    let off_y = 0;

    let alpha_u8 = (alpha.clamp(0.0, 1.0) * 245.0).round() as u8;
    let cr = rgb_to_colorref(color);
    let color_changed = EDGE_COLORREF.swap(cr, Ordering::Relaxed) != cr;

    // 0=上边，1=右边，2=下边，3=左边（严格直角长方形纯色边）
    let geoms = [
        (rect.left + off_x, rect.top, cur_w, t),
        (rect.right - t, rect.top + off_y, t, cur_h),
        (rect.left + off_x, rect.bottom - t, cur_w, t),
        (rect.left, rect.top + off_y, t, cur_h),
    ];

    unsafe {
        for (edge, (x, y, ew, eh)) in w.edges.iter().zip(geoms.into_iter()) {
            let _ = SetLayeredWindowAttributes(*edge, COLORREF(0), alpha_u8, LWA_ALPHA);
            let _ = SetWindowPos(*edge, Some(HWND_TOPMOST), x, y, ew, eh, SWP_NOACTIVATE);
            if color_changed {
                let _ = InvalidateRect(Some(*edge), None, false);
            }
        }
    }
}

/// 重新把边框/时间码提到 topmost 组最上层。
/// 任务栏本身也是 topmost，点击任务栏后它会压到普通置顶窗口之上；录制期间低频重提一次保证红框不被任务栏盖住。
fn raise_overlay(w: Windows, border_ok: bool, bar_ok: bool) {
    unsafe {
        if border_ok {
            for edge in &w.edges {
                let _ = SetWindowPos(
                    *edge,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
        }
        if bar_ok {
            let _ = SetWindowPos(
                w.bar,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }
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

fn run(rx: Receiver<OverlayCommand>) {
    let mut windows: Option<Windows> = None;
    let mut visual: Option<Visual> = None;
    let mut bar_canvas = Canvas::new(1, 1);
    let mut bar_surface = LayeredSurface::new();
    let mut gdi: Option<Gdi> = None;
    let mut last_progress = f32::NAN;
    let mut last_alpha = f32::NAN;
    let mut last_color = (0u8, 0u8, 0u8);
    let mut last_raise = Instant::now();
    let mut bar_shown = false;

    loop {
        let first = match rx.recv() {
            Ok(command) => command,
            Err(_) => break,
        };
        if !handle_command(
            first,
            &mut windows,
            &mut visual,
            &mut gdi,
            &mut last_progress,
            &mut last_alpha,
            &mut bar_shown,
        ) {
            break;
        }
        let mut wait_ms = 16u64;
        loop {
            if visual.is_none() {
                break;
            }
            let mut pump = MSG::default();
            unsafe {
                while PeekMessageW(&mut pump, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&pump);
                    DispatchMessageW(&pump);
                }
            }
            match rx.recv_timeout(Duration::from_millis(wait_ms)) {
                Ok(command) => {
                    if !handle_command(
                        command,
                        &mut windows,
                        &mut visual,
                        &mut gdi,
                        &mut last_progress,
                        &mut last_alpha,
                        &mut bar_shown,
                    ) {
                        return;
                    }
                    if visual.is_none() {
                        break;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let Some(state) = visual.as_mut() else { break };
            let now = Instant::now();
            let dt = now.saturating_duration_since(state.last_tick).min(Duration::from_millis(80));
            state.last_tick = now;
            state.tick(dt);

            if state.finished() {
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
                bar_shown = false;
                last_progress = f32::NAN;
                last_alpha = f32::NAN;
                break;
            }
            let Some(w) = windows.as_ref() else { continue };
            if now.duration_since(last_raise) >= Duration::from_millis(180) {
                raise_overlay(*w, state.border_ok, state.bar_ok);
                last_raise = now;
            }
            let scale = dpi_scale(*w);
            if gdi.as_ref().map(|g| (g.scale - scale).abs() > 0.05).unwrap_or(true) {
                gdi = unsafe { Gdi::new(scale) };
            }
            let Some(gdi_ref) = gdi.as_ref() else { continue };

            let color = state.color_u8();
            let alpha = state.alpha;
            let progress = state.progress;

            let edge_changed = last_progress.is_nan()
                || (progress - last_progress).abs() > 0.002
                || (alpha - last_alpha).abs() > 0.004
                || color != last_color;
            if state.border_ok && edge_changed {
                update_edges(*w, &state.spec.rect, progress, alpha, color, scale, state.spec.border_px);
                last_progress = progress;
                last_alpha = alpha;
                last_color = color;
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
                    }
                }
            } else if bar_shown {
                unsafe {
                    let _ = ShowWindow(w.bar, SW_HIDE);
                }
                bar_shown = false;
            }

            wait_ms = if state.is_transitioning() || state.exiting {
                16
            } else if matches!(state.mode, OverlayMode::Recording) && state.animated {
                75
            } else {
                150
            };
        }
    }
}

fn handle_command(
    command: OverlayCommand,
    windows: &mut Option<Windows>,
    visual: &mut Option<Visual>,
    gdi: &mut Option<Gdi>,
    last_progress: &mut f32,
    last_alpha: &mut f32,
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
            // 先把四条边定位到最终几何并压到零透明度，再显示，避免首帧在 (0,0) 闪 1×1 小点。
            update_edges(w, &state.spec.rect, 1.0, state.alpha, pre_color, scale, state.spec.border_px);
            if state.border_ok {
                show_edges(w);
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
    if message == windows::Win32::UI::WindowsAndMessaging::WM_PAINT {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let brush = CreateSolidBrush(COLORREF(EDGE_COLORREF.load(Ordering::Relaxed)));
        let _ = FillRect(hdc, &ps.rcPaint, brush);
        let _ = DeleteObject(HGDIOBJ(brush.0));
        let _ = EndPaint(hwnd, &ps);
        return LRESULT(0);
    }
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
}
