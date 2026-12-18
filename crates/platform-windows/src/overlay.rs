//! 录制边框与控制条：独立线程上的两个分层窗口，点击穿透、置顶、不进任务栏。
//!
//! 默认用 SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE) 排除在采集之外；排除失败就隐藏对应元素。
//! 动画有进入、暂停、继续、结束四种状态，可被新的状态打断；系统开启“减少动态效果”时直接切换。

use std::ffi::c_void;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use recframe_core::log;
use windows::core::{PCWSTR, BOOL};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GetDC, ReleaseDC,
    SelectObject, SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, AC_SRC_OVER,
    ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CALCRECT, DT_LEFT, DT_NOPREFIX,
    DT_SINGLELINE, DT_TOP, HDC, HFONT, HGDIOBJ, OUT_DEFAULT_PRECIS, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetSystemMetrics, PeekMessageW, RegisterClassExW,
    SetWindowDisplayAffinity, ShowWindow, SystemParametersInfoW, TranslateMessage, UpdateLayeredWindow, MSG,
    PM_REMOVE, SM_YVIRTUALSCREEN, SPI_GETCLIENTAREAANIMATION, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA,
    WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::ui;

const OVERLAY_CLASS: &str = "RecFrameOverlay";

const REC_COLOR: (u8, u8, u8) = (232, 54, 62);
const PAUSE_COLOR: (u8, u8, u8) = ui::PAUSE;
const COUNT_COLOR: (u8, u8, u8) = ui::COUNT;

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
}

enum OverlayCommand {
    Show(ShowSpec),
    Mode(OverlayMode),
    Hide,
}

/// 发给界面线程的句柄；不显示时后台线程阻塞等待，不占 CPU。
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
    border: HWND,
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
    font_hint: HFONT,
}

unsafe impl Send for Gdi {}

impl Gdi {
    pub(crate) unsafe fn new(scale: f32) -> Option<Self> {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let width = (1200.0 * scale).round() as i32;
        let height = (96.0 * scale).round() as i32;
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
        let make = |px: f32, weight: i32, face: &str| -> HFONT {
            let wide_face: Vec<u16> = face.encode_utf16().chain(std::iter::once(0)).collect();
            CreateFontW(
                -(px * scale).round() as i32,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                PCWSTR(wide_face.as_ptr()),
            )
        };
        Some(Self {
            scale,
            dc,
            bitmap: HGDIOBJ(bitmap.0),
            old,
            bits: bits as *mut u32,
            width,
            height,
            font_bold: make(12.5, 700, "Microsoft YaHei UI"),
            font_mono: make(13.5, 700, "Consolas"),
            font_hint: make(11.5, 400, "Microsoft YaHei UI"),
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
            let _ = DeleteObject(HGDIOBJ(self.font_hint.0));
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

    /// 以 premultiplied alpha 把直通颜色按覆盖率叠到透明画布上。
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
        let packed = ((oa.round().clamp(0.0, 255.0) as u32) << 24)
            | ((r.round().clamp(0.0, 255.0) as u32) << 16)
            | ((g.round().clamp(0.0, 255.0) as u32) << 8)
            | b.round().clamp(0.0, 255.0) as u32;
        self.pixels[index] = packed;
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

    // 跳过矩形内部空白区域，大幅减少 1080p/4K 边框绘制耗时。
    let skip_x0 = (x + thickness + r + 1.0).ceil() as i32;
    let skip_x1 = (x + w - thickness - r - 1.0).floor() as i32;
    let skip_y0 = (y + thickness + 1.0).ceil() as i32;
    let skip_y1 = (y + h - thickness - 1.0).floor() as i32;
    let skip_top_x = (x + thickness + 1.0).ceil() as i32;
    let skip_bot_x = (x + w - thickness - 1.0).floor() as i32;
    let skip_mid_y0 = (y + thickness + r + 1.0).ceil() as i32;
    let skip_mid_y1 = (y + h - thickness - r - 1.0).floor() as i32;

    for py in y0..y1 {
        let fy = py as f32 + 0.5;
        let in_mid_y = py >= skip_mid_y0 && py < skip_mid_y1;
        let in_inner_y = py >= skip_y0 && py < skip_y1;
        let mut px = x0;
        while px < x1 {
            if in_mid_y && px == skip_top_x && skip_bot_x > skip_top_x {
                px = skip_bot_x.min(x1);
                continue;
            }
            if in_inner_y && px == skip_x0 && skip_x1 > skip_x0 {
                px = skip_x1.min(x1);
                continue;
            }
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
            let outer_cov = (0.5 - outer).clamp(0.0, 1.0);
            let inner_cov = (0.5 - inner).clamp(0.0, 1.0);
            let coverage = (outer_cov - inner_cov).clamp(0.0, 1.0);
            if coverage > 0.0 {
                canvas.blend((py * canvas.width + px) as usize, color, alpha * coverage);
            }
            px += 1;
        }
    }
}

/// 仅在四个圆角段绘制加粗取景角标，和底框共享完全一致的圆角曲线。
fn stroke_corner_brackets(
    canvas: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    thickness: f32,
    arm: f32,
    color: (u8, u8, u8),
    alpha: f32,
) {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let inner_r = (r - thickness).max(0.0);
    let zones = [
        (x - 1.0, y - 1.0, x + arm, y + arm),
        (x + w - arm, y - 1.0, x + w + 1.0, y + arm),
        (x - 1.0, y + h - arm, x + arm, y + h + 1.0),
        (x + w - arm, y + h - arm, x + w + 1.0, y + h + 1.0),
    ];
    for (zx0, zy0, zx1, zy1) in zones {
        let x0 = (zx0.floor() as i32).max(0);
        let y0 = (zy0.floor() as i32).max(0);
        let x1 = (zx1.ceil() as i32).min(canvas.width);
        let y1 = (zy1.ceil() as i32).min(canvas.height);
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
        let used = (gdi.width * gdi.height) as usize;
        std::ptr::write_bytes(gdi.bits, 0, used);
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

fn present(hwnd: HWND, dst_x: i32, dst_y: i32, canvas: &Canvas) {
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: canvas.width,
                biHeight: -canvas.height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
            return;
        };
        if !bits.is_null() {
            std::ptr::copy_nonoverlapping(canvas.pixels.as_ptr(), bits as *mut u32, canvas.pixels.len());
        }
        let old = SelectObject(dc, HGDIOBJ(bitmap.0));
        let dst = POINT { x: dst_x, y: dst_y };
        let size = SIZE { cx: canvas.width, cy: canvas.height };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: 1 };
        let _ = UpdateLayeredWindow(
            hwnd,
            Some(screen),
            Some(&dst),
            Some(&size),
            Some(dc),
            Some(&src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        SelectObject(dc, old);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
    }
}

fn lerp_color(from: (u8, u8, u8), to: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    (
        (from.0 as f32 + (to.0 as f32 - from.0 as f32) * t).round() as u8,
        (from.1 as f32 + (to.1 as f32 - from.1 as f32) * t).round() as u8,
        (from.2 as f32 + (to.2 as f32 - from.2 as f32) * t).round() as u8,
    )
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
    alpha: f32,
    color: (u8, u8, u8),
    target_color: (u8, u8, u8),
    exiting: bool,
    animated: bool,
    elapsed: Duration,
    last_tick: Instant,
    border_ok: bool,
    bar_ok: bool,
    last_second: u64,
}

impl Visual {
    pub(crate) fn new(spec: ShowSpec) -> Self {
        let animated = !reduce_motion();
        let mode = spec.mode;
        let color = mode_color(mode);
        Self {
            spec,
            mode,
            alpha: if animated { 0.0 } else { 1.0 },
            color: if animated { (22, 24, 28) } else { color },
            target_color: color,
            exiting: false,
            animated,
            elapsed: Duration::ZERO,
            last_tick: Instant::now(),
            border_ok: true,
            bar_ok: true,
            last_second: u64::MAX,
        }
    }

    fn set_mode(&mut self, mode: OverlayMode) {
        if self.exiting {
            return;
        }
        self.mode = mode;
        self.target_color = mode_color(mode);
        if !self.animated {
            self.color = self.target_color;
        }
    }

    fn tick(&mut self, dt: Duration) {
        if matches!(self.mode, OverlayMode::Recording) && !self.exiting {
            self.elapsed += dt;
        }
        if self.exiting {
            if self.animated {
                self.alpha = (self.alpha - dt.as_secs_f32() / 0.18).max(0.0);
            } else {
                self.alpha = 0.0;
            }
            return;
        }
        if self.animated {
            self.alpha = (self.alpha + dt.as_secs_f32() / 0.24).min(1.0);
            let blend = (dt.as_secs_f32() / 0.22).min(1.0);
            self.color = lerp_color(self.color, self.target_color, blend * 1.8);
        } else {
            self.alpha = 1.0;
            self.color = self.target_color;
        }
    }

    fn finished(&self) -> bool {
        self.exiting && self.alpha <= 0.02
    }
}

fn run(rx: Receiver<OverlayCommand>) {
    let mut windows: Option<Windows> = None;
    let mut visual: Option<Visual> = None;
    let mut border_canvas = Canvas::new(1, 1);
    let mut bar_canvas = Canvas::new(1, 1);
    let mut gdi: Option<Gdi> = None;
    let mut last_border_alpha = f32::NAN;
    let mut last_border_color = (0u8, 0u8, 0u8);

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
            &mut border_canvas,
            &mut last_border_alpha,
        ) {
            break;
        }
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
            match rx.recv_timeout(Duration::from_millis(16)) {
                Ok(command) => {
                    if !handle_command(
                        command,
                        &mut windows,
                        &mut visual,
                        &mut gdi,
                        &mut border_canvas,
                        &mut last_border_alpha,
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
            let dt = now.saturating_duration_since(state.last_tick).min(Duration::from_millis(100));
            state.last_tick = now;
            state.tick(dt);

            if state.finished() {
                if let Some(w) = windows.as_ref() {
                    unsafe {
                        let _ = ShowWindow(w.border, SW_HIDE);
                        let _ = ShowWindow(w.bar, SW_HIDE);
                    }
                }
                visual = None;
                border_canvas.clear();
                bar_canvas.clear();
                last_border_alpha = f32::NAN;
                break;
            }
            let Some(w) = windows.as_ref() else { continue };
            let scale = dpi_scale(*w);
            if gdi.as_ref().map(|g| (g.scale - scale).abs() > 0.05).unwrap_or(true) {
                gdi = unsafe { Gdi::new(scale) };
            }
            let Some(gdi_ref) = gdi.as_ref() else { continue };

            let alpha = state.alpha;
            let color = state.color;

            let changed = last_border_alpha.is_nan()
                || (alpha - last_border_alpha).abs() > 0.004
                || color != last_border_color;
            if state.border_ok && state.spec.rect.right > state.spec.rect.left {
                if changed || border_canvas.width <= 1 {
                    render_border(&mut border_canvas, &state.spec.rect, color, alpha, scale);
                    present(w.border, state.spec.rect.left, state.spec.rect.top, &border_canvas);
                    last_border_alpha = alpha;
                    last_border_color = color;
                }
            }

            if state.bar_ok {
                let second = state.elapsed.as_secs();
                let pulse = matches!(state.mode, OverlayMode::Recording) && state.animated;
                let need_redraw = changed || pulse || second != state.last_second || state.last_second == u64::MAX;
                if need_redraw {
                    render_bar(&mut bar_canvas, gdi_ref, state, scale, alpha, color);
                    let (bar_x, bar_y) = bar_position(&state.spec, bar_canvas.width, bar_canvas.height, scale);
                    present(w.bar, bar_x, bar_y, &bar_canvas);
                    state.last_second = second;
                }
            }
        }
    }
}

fn handle_command(
    command: OverlayCommand,
    windows: &mut Option<Windows>,
    visual: &mut Option<Visual>,
    gdi: &mut Option<Gdi>,
    border_canvas: &mut Canvas,
    last_border_alpha: &mut f32,
) -> bool {
    match command {
        OverlayCommand::Show(spec) => {
            let w = ensure_windows(windows);
            let Some(w) = w else { return true };
            let scale = dpi_scale(w);
            if gdi.as_ref().map(|g| (g.scale - scale).abs() > 0.05).unwrap_or(true) {
                *gdi = unsafe { Gdi::new(scale) };
            }
            border_canvas.clear();
            *last_border_alpha = f32::NAN;
            let mut state = Visual::new(spec);
            state.border_ok = apply_affinity(w.border, state.spec.exclude_border, "录制边框");
            state.bar_ok = apply_affinity(w.bar, state.spec.exclude_bar, "控制条");
            unsafe {
                if state.border_ok {
                    let _ = ShowWindow(w.border, SW_SHOWNOACTIVATE);
                } else {
                    let _ = ShowWindow(w.border, SW_HIDE);
                }
                if state.bar_ok {
                    let _ = ShowWindow(w.bar, SW_SHOWNOACTIVATE);
                } else {
                    let _ = ShowWindow(w.bar, SW_HIDE);
                }
            }
            *visual = Some(state);
        }
        OverlayCommand::Mode(mode) => {
            if let Some(state) = visual.as_mut() {
                state.set_mode(mode);
            }
        }
        OverlayCommand::Hide => {
            if let Some(state) = visual.as_mut() {
                state.exiting = true;
            }
        }
    }
    true
}

fn ensure_windows(windows: &mut Option<Windows>) -> Option<Windows> {
    if let Some(existing) = windows.as_ref() {
        return Some(Windows { border: existing.border, bar: existing.bar });
    }
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        let class = wide(OVERLAY_CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(overlay_proc),
            hInstance: HINSTANCE(module.0),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let make = |title: &str| -> Option<HWND> {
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
        let border = make("RecFrameBorder")?;
        let bar = make("RecFrameBar")?;
        *windows = Some(Windows { border, bar });
        Some(Windows { border, bar })
    }
}

fn dpi_scale(windows: Windows) -> f32 {
    let dpi = unsafe { GetDpiForWindow(windows.border) };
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
            if exclude {
                log::info(format!("{label}已设置从采集中排除"));
            }
            true
        }
        Err(err) => {
            if exclude {
                log::error(format!("{label}无法设置从采集中排除，已隐藏：{err}"));
                false
            } else {
                true
            }
        }
    }
}

fn render_border(canvas: &mut Canvas, rect: &RECT, color: (u8, u8, u8), alpha: f32, scale: f32) {
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    if w < 12 || h < 12 {
        return;
    }
    canvas.resize(w, h);
    canvas.clear();
    let s = scale.max(1.0);
    let inset = 1.5 * s;
    let radius = 10.0 * s;
    let bw = (w as f32 - 2.0 * inset).max(4.0);
    let bh = (h as f32 - 2.0 * inset).max(4.0);

    // 柔和暗色外衬 + 克制细红框 + 索尼监看风格圆角加粗取景角标
    stroke_round_rect(canvas, inset - 0.8 * s, inset - 0.8 * s, bw + 1.6 * s, bh + 1.6 * s, radius + 0.8 * s, 1.0 * s, (18, 20, 24), 0.36 * alpha);
    stroke_round_rect(canvas, inset, inset, bw, bh, radius, 1.6 * s, color, 0.44 * alpha);
    let arm = (26.0 * s).min(bw * 0.28).min(bh * 0.28);
    stroke_corner_brackets(canvas, inset, inset, bw, bh, radius, 3.6 * s, arm, color, 0.98 * alpha);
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
    let (status, key1, action1, key2, action2) = match state.mode {
        OverlayMode::Recording => (
            "REC".to_string(),
            state.spec.start_stop.clone(),
            "结束".to_string(),
            state.spec.pause_resume.clone(),
            "暂停".to_string(),
        ),
        OverlayMode::Paused => (
            "已暂停".to_string(),
            state.spec.pause_resume.clone(),
            "继续".to_string(),
            state.spec.start_stop.clone(),
            "结束".to_string(),
        ),
        OverlayMode::Countdown(seconds) => (
            "倒计时".to_string(),
            format!("{seconds}s"),
            "后开始".to_string(),
            state.spec.start_stop.clone(),
            "取消".to_string(),
        ),
    };
    let clock = format_clock(state.elapsed);
    let show_clock = !matches!(state.mode, OverlayMode::Countdown(_));

    let pad = (14.0 * s).round() as i32;
    let gap = (9.0 * s).round() as i32;
    let dot = (8.0 * s).round() as i32;
    let cap_px = (7.0 * s).round() as i32;
    let cap_gap = (5.0 * s).round() as i32;

    let (status_w, status_h) = gdi.measure(gdi.font_bold, &status);
    let (clock_w, clock_h) = if show_clock { gdi.measure(gdi.font_mono, &clock) } else { (0, 0) };
    let (k1_w, k1_h) = gdi.measure(gdi.font_hint, &key1);
    let (a1_w, a1_h) = gdi.measure(gdi.font_hint, &action1);
    let (k2_w, k2_h) = gdi.measure(gdi.font_hint, &key2);
    let (a2_w, a2_h) = gdi.measure(gdi.font_hint, &action2);

    let div_gap = (10.0 * s).round() as i32;
    let div_w = 1 + div_gap * 2;
    let height = (36.0 * s).round() as i32;
    let width = pad
        + dot
        + gap
        + status_w
        + if show_clock { div_w + clock_w } else { 0 }
        + div_w
        + (k1_w + cap_px * 2)
        + cap_gap
        + a1_w
        + (10.0 * s).round() as i32
        + (k2_w + cap_px * 2)
        + cap_gap
        + a2_w
        + pad;

    canvas.resize(width, height);
    canvas.clear();

    fill_round_rect(canvas, 0.0, 0.0, width as f32, height as f32, height as f32 * 0.5, (22, 24, 28), 0.90 * alpha);
    stroke_round_rect(
        canvas,
        0.5,
        0.5,
        width as f32 - 1.0,
        height as f32 - 1.0,
        height as f32 * 0.5 - 0.5,
        1.0 * s,
        (255, 255, 255),
        0.14 * alpha,
    );

    let cy = height as f32 * 0.5;
    let dot_alpha = if matches!(state.mode, OverlayMode::Recording) && state.animated {
        let t = (state.elapsed.as_secs_f32() * 1.4).sin() * 0.5 + 0.5;
        0.58 + 0.42 * t
    } else {
        1.0
    };
    fill_round_rect(
        canvas,
        pad as f32 - 2.5 * s,
        cy - dot as f32 * 0.5 - 2.5 * s,
        dot as f32 + 5.0 * s,
        dot as f32 + 5.0 * s,
        (dot as f32 + 5.0 * s) * 0.5,
        color,
        0.24 * alpha * dot_alpha,
    );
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
    draw_text(canvas, gdi, gdi.font_bold, &status, x, (height - status_h) / 2, (247, 244, 238), alpha);
    x += status_w;

    let div_h = (14.0 * s).round() as i32;
    let div_y = (height - div_h) / 2;

    if show_clock {
        x += div_gap;
        fill_rect(canvas, x, div_y, 1, div_h, (255, 255, 255), 0.16 * alpha);
        x += 1 + div_gap;
        draw_text(canvas, gdi, gdi.font_mono, &clock, x, (height - clock_h) / 2, (247, 244, 238), alpha);
        x += clock_w;
    }

    x += div_gap;
    fill_rect(canvas, x, div_y, 1, div_h, (255, 255, 255), 0.16 * alpha);
    x += 1 + div_gap;

    let cap_h = (20.0 * s).round() as i32;
    let cap_y = (height - cap_h) / 2;

    let k1_box = k1_w + cap_px * 2;
    fill_round_rect(canvas, x as f32, cap_y as f32, k1_box as f32, cap_h as f32, 5.0 * s, (255, 255, 255), 0.12 * alpha);
    draw_text(canvas, gdi, gdi.font_hint, &key1, x + cap_px, (height - k1_h) / 2, (245, 243, 239), 0.94 * alpha);
    x += k1_box + cap_gap;
    draw_text(canvas, gdi, gdi.font_hint, &action1, x, (height - a1_h) / 2, (206, 203, 196), 0.88 * alpha);
    x += a1_w + (10.0 * s).round() as i32;

    let k2_box = k2_w + cap_px * 2;
    fill_round_rect(canvas, x as f32, cap_y as f32, k2_box as f32, cap_h as f32, 5.0 * s, (255, 255, 255), 0.12 * alpha);
    draw_text(canvas, gdi, gdi.font_hint, &key2, x + cap_px, (height - k2_h) / 2, (245, 243, 239), 0.94 * alpha);
    x += k2_box + cap_gap;
    draw_text(canvas, gdi, gdi.font_hint, &action2, x, (height - a2_h) / 2, (206, 203, 196), 0.88 * alpha);
}

fn bar_position(spec: &ShowSpec, bar_w: i32, bar_h: i32, scale: f32) -> (i32, i32) {
    let margin = (14.0 * scale).round() as i32;
    let rect_w = spec.rect.right - spec.rect.left;
    let vs_top = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let x = spec.rect.left + ((rect_w - bar_w) / 2).max(4);
    let above_y = spec.rect.top - bar_h - (8.0 * scale).round() as i32;
    let y = if above_y >= vs_top + 4 {
        above_y
    } else {
        (spec.rect.top + margin).min((spec.rect.bottom - bar_h - 4).max(spec.rect.top + 4))
    };
    (x, y)
}

unsafe extern "system" fn overlay_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, message, wparam, lparam)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}
