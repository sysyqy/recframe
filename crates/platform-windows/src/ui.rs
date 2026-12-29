//! 统一视觉令牌、双缓冲 SDF 抗锯齿绘图、DWM 窗口外观、单色线性图标与自绘控件。

use std::ffi::c_void;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWCP_ROUND, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWM_WINDOW_CORNER_PREFERENCE,
};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
    GetDC, GetMonitorInfoW, MonitorFromPoint, ReleaseDC, SelectObject, SetBkMode, SetTextColor, StretchDIBits,
    ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS,
    DRAW_TEXT_FORMAT, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_TOP,
    DT_VCENTER, DT_WORDBREAK, HBITMAP, HDC, HFONT, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS,
    SRCCOPY, TRANSPARENT,
};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, GetCursorPos, GetSystemMetrics, SendMessageW, SystemParametersInfoW,
    HICON, ICONINFO, ICON_BIG, ICON_SMALL, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA, WM_SETICON,
};

use crate::win::wide;

// ---------------------------------------------------------------------------
// 色彩令牌（中性现代工业冷白/浅灰阶，高对比利落无冗余）
// ---------------------------------------------------------------------------

pub const CANVAS: (u8, u8, u8) = (250, 249, 245);
pub const SIDEBAR: (u8, u8, u8) = (243, 240, 232);
pub const CARD: (u8, u8, u8) = (255, 255, 255);
pub const CARD_ALT: (u8, u8, u8) = (251, 250, 246);
pub const CONTROL_BG: (u8, u8, u8) = (246, 244, 238);
pub const INPUT: (u8, u8, u8) = (255, 255, 255);
pub const INPUT_DISABLED: (u8, u8, u8) = (241, 238, 230);
pub const BORDER: (u8, u8, u8) = (230, 225, 213);
pub const BORDER_STRONG: (u8, u8, u8) = (207, 200, 183);
pub const DIVIDER: (u8, u8, u8) = (236, 232, 221);
pub const HOVER: (u8, u8, u8) = (239, 234, 224);
pub const SELECTED_BG: (u8, u8, u8) = (248, 227, 220);
pub const INK: (u8, u8, u8) = (20, 20, 19);
pub const INK_MUTED: (u8, u8, u8) = (69, 67, 61);
pub const INK_SUB: (u8, u8, u8) = (124, 120, 108);
pub const INK_DISABLED: (u8, u8, u8) = (180, 176, 163);
pub const ACCENT: (u8, u8, u8) = (210, 64, 44);
pub const ACCENT_DEEP: (u8, u8, u8) = (174, 47, 30);
pub const ACCENT_SOFT: (u8, u8, u8) = (246, 226, 219);
pub const PRIMARY_BG: (u8, u8, u8) = (20, 20, 19);
pub const PRIMARY_HOVER: (u8, u8, u8) = (43, 42, 38);
pub const PRIMARY_PRESSED: (u8, u8, u8) = (0, 0, 0);
pub const PRIMARY_TEXT: (u8, u8, u8) = (250, 249, 245);
pub const TOGGLE_OFF: (u8, u8, u8) = (213, 208, 195);
pub const REC: (u8, u8, u8) = (242, 53, 60);
pub const REC_BRAND: (u8, u8, u8) = (229, 57, 53);
/// 空闲状态的中性品牌色：不再用红色，避免被误认为正在录制。
pub const BRAND_IDLE: (u8, u8, u8) = (96, 108, 128);
pub const PAUSE: (u8, u8, u8) = (217, 142, 43);
pub const COUNT: (u8, u8, u8) = (37, 99, 235);

pub const fn colorref(c: (u8, u8, u8)) -> COLORREF {
    COLORREF(((c.2 as u32) << 16) | ((c.1 as u32) << 8) | (c.0 as u32))
}

#[inline]
pub const fn pack_opaque(c: (u8, u8, u8)) -> u32 {
    0xFF00_0000 | ((c.0 as u32) << 16) | ((c.1 as u32) << 8) | (c.2 as u32)
}

#[inline]
pub const fn pack_premul(c: (u8, u8, u8), a: u8) -> u32 {
    let af = a as u32;
    let r = (c.0 as u32 * af + 127) / 255;
    let g = (c.1 as u32 * af + 127) / 255;
    let b = (c.2 as u32 * af + 127) / 255;
    (af << 24) | (r << 16) | (g << 8) | b
}

pub fn dpi_for_window(hwnd: HWND) -> i32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd) as i32;
        if dpi >= 96 {
            dpi
        } else {
            (GetDpiForSystem() as i32).max(96)
        }
    }
}

pub fn monitor_work_rect_under_cursor() -> RECT {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut info).as_bool() {
                return info.rcWork;
            }
        }
        let mut work = RECT::default();
        if SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut work as *mut RECT as *mut c_void),
            Default::default(),
        )
        .is_ok()
            && work.right > work.left
            && work.bottom > work.top
        {
            return work;
        }
        RECT {
            left: 0,
            top: 0,
            right: GetSystemMetrics(SM_CXSCREEN).max(800),
            bottom: GetSystemMetrics(SM_CYSCREEN).max(600),
        }
    }
}

/// Windows 11 圆角与暖纸标题栏，Windows 10 上自动忽略不支持的属性。
pub fn apply_window_chrome(hwnd: HWND) {
    unsafe {
        let dark = 0i32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let corner: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const DWM_WINDOW_CORNER_PREFERENCE as *const c_void,
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
        let caption = colorref(CANVAS);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &caption as *const COLORREF as *const c_void,
            std::mem::size_of::<COLORREF>() as u32,
        );
        let text = colorref(INK);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TEXT_COLOR,
            &text as *const COLORREF as *const c_void,
            std::mem::size_of::<COLORREF>() as u32,
        );
        let border = colorref(BORDER_STRONG);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border as *const COLORREF as *const c_void,
            std::mem::size_of::<COLORREF>() as u32,
        );
    }
}

// 统一使用 Windows 10/11 原生内置无衬线字体，避免缺失字体回退为宋体。
pub const FONT_SERIF: &str = "Microsoft YaHei UI";
pub const FONT_READER: &str = "Microsoft YaHei UI";
pub const FONT_SIGNATURE: &str = "Microsoft YaHei UI";
pub const FONT_MONO: &str = "Consolas";

/// 桌面端直接使用 Windows 自带字体，不再把几十万字节的中文字体塞进 exe。
pub fn ensure_fonts_loaded() {}

pub fn make_font_face(dpi: i32, px: f32, weight: i32, face: &str) -> HFONT {
    let height = -((px * dpi.max(96) as f32 / 96.0).round() as i32);
    let face = wide(face);
    unsafe {
        CreateFontW(
            height,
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
            PCWSTR(face.as_ptr()),
        )
    }
}

/// 不透明双缓冲窗口（设置页、弹窗）使用 ClearType 子像素渲染，文字更锐利。
pub fn make_font_face_cleartype(dpi: i32, px: f32, weight: i32, face: &str) -> HFONT {
    let height = -((px * dpi.max(96) as f32 / 96.0).round() as i32);
    let face = wide(face);
    unsafe {
        CreateFontW(
            height,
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
            CLEARTYPE_QUALITY,
            0,
            PCWSTR(face.as_ptr()),
        )
    }
}

pub fn make_font(dpi: i32, px: f32, weight: i32, mono: bool) -> HFONT {
    make_font_face(dpi, px, weight, if mono { FONT_MONO } else { FONT_SERIF })
}

pub fn set_window_icons(hwnd: HWND, small: HICON, big: HICON) {
    unsafe {
        if !small.0.is_null() {
            let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(small.0 as isize)));
        }
        if !big.0.is_null() {
            let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(big.0 as isize)));
        }
    }
}

// ---------------------------------------------------------------------------
// 32 位 BGRA 抗锯齿画布
// ---------------------------------------------------------------------------

pub struct Surface {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

impl Surface {
    pub fn new(width: i32, height: i32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            width: w,
            height: h,
            pixels: vec![0; (w * h) as usize],
        }
    }

    pub fn resize(&mut self, width: i32, height: i32) {
        let w = width.max(1);
        let h = height.max(1);
        self.width = w;
        self.height = h;
        self.pixels.resize((w * h) as usize, 0);
    }

    pub fn fill(&mut self, color: (u8, u8, u8)) {
        self.pixels.fill(pack_opaque(color));
    }

    pub fn clear_transparent(&mut self) {
        self.pixels.fill(0);
    }

    /// 在不透明画布上按覆盖率混合颜色。
    #[inline]
    pub fn blend_opaque(&mut self, x: i32, y: i32, color: (u8, u8, u8), alpha: f32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        let a = alpha.clamp(0.0, 1.0);
        if a <= 0.001 {
            return;
        }
        let idx = (y * self.width + x) as usize;
        if a >= 0.999 {
            self.pixels[idx] = pack_opaque(color);
            return;
        }
        let dst = self.pixels[idx];
        let dr = ((dst >> 16) & 0xFF) as f32;
        let dg = ((dst >> 8) & 0xFF) as f32;
        let db = (dst & 0xFF) as f32;
        let inv = 1.0 - a;
        let r = (color.0 as f32 * a + dr * inv).round().clamp(0.0, 255.0) as u32;
        let g = (color.1 as f32 * a + dg * inv).round().clamp(0.0, 255.0) as u32;
        let b = (color.2 as f32 * a + db * inv).round().clamp(0.0, 255.0) as u32;
        self.pixels[idx] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
    }

    /// 在带透明通道的画布上做 premultiplied alpha 混合（用于托盘图标、悬浮层）。
    #[inline]
    pub fn blend_premul(&mut self, x: i32, y: i32, color: (u8, u8, u8), alpha: f32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        let a = alpha.clamp(0.0, 1.0);
        if a <= 0.001 {
            return;
        }
        let idx = (y * self.width + x) as usize;
        let dst = self.pixels[idx];
        let dr = ((dst >> 16) & 0xFF) as f32;
        let dg = ((dst >> 8) & 0xFF) as f32;
        let db = (dst & 0xFF) as f32;
        let da = ((dst >> 24) & 0xFF) as f32;
        let inv = 1.0 - a;
        let r = (color.0 as f32 * a + dr * inv).round().clamp(0.0, 255.0) as u32;
        let g = (color.1 as f32 * a + dg * inv).round().clamp(0.0, 255.0) as u32;
        let b = (color.2 as f32 * a + db * inv).round().clamp(0.0, 255.0) as u32;
        let oa = (255.0 * a + da * inv).round().clamp(0.0, 255.0) as u32;
        self.pixels[idx] = (oa << 24) | (r << 16) | (g << 8) | b;
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: (u8, u8, u8), alpha: f32) {
        let x0 = (x.floor() as i32).max(0);
        let y0 = (y.floor() as i32).max(0);
        let x1 = ((x + w).ceil() as i32).min(self.width);
        let y1 = ((y + h).ceil() as i32).min(self.height);
        for py in y0..y1 {
            let cy = ((y + h).min(py as f32 + 1.0) - y.max(py as f32)).clamp(0.0, 1.0);
            if cy <= 0.0 {
                continue;
            }
            for px in x0..x1 {
                let cx = ((x + w).min(px as f32 + 1.0) - x.max(px as f32)).clamp(0.0, 1.0);
                if cx > 0.0 {
                    self.blend_opaque(px, py, color, alpha * cx * cy);
                }
            }
        }
    }

    pub fn fill_round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: (u8, u8, u8), alpha: f32) {
        if w <= 0.0 || h <= 0.0 || alpha <= 0.0 {
            return;
        }
        let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
        let x0 = (x.floor() as i32).max(0);
        let y0 = (y.floor() as i32).max(0);
        let x1 = ((x + w).ceil() as i32).min(self.width);
        let y1 = ((y + h).ceil() as i32).min(self.height);
        let safe_left = (x + r + 1.0).ceil() as i32;
        let safe_right = (x + w - r - 1.0).floor() as i32;
        let safe_top = (y + 1.0).ceil() as i32;
        let safe_bottom = (y + h - 1.0).floor() as i32;
        let fast_opaque = alpha >= 0.999;
        let packed = pack_opaque(color);
        for py in y0..y1 {
            if py >= safe_top && py < safe_bottom && safe_right > safe_left {
                let row = (py * self.width) as usize;
                for px in x0..safe_left.min(x1) {
                    let sd = sdf_round_rect(px as f32 + 0.5, py as f32 + 0.5, x, y, w, h, r);
                    let cov = (0.5 - sd).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend_opaque(px, py, color, alpha * cov);
                    }
                }
                let mid_start = safe_left.max(x0);
                let mid_end = safe_right.min(x1);
                if mid_end > mid_start {
                    if fast_opaque {
                        self.pixels[row + mid_start as usize..row + mid_end as usize].fill(packed);
                    } else {
                        for px in mid_start..mid_end {
                            self.blend_opaque(px, py, color, alpha);
                        }
                    }
                }
                for px in safe_right.max(x0)..x1 {
                    let sd = sdf_round_rect(px as f32 + 0.5, py as f32 + 0.5, x, y, w, h, r);
                    let cov = (0.5 - sd).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend_opaque(px, py, color, alpha * cov);
                    }
                }
                continue;
            }
            for px in x0..x1 {
                let sd = sdf_round_rect(px as f32 + 0.5, py as f32 + 0.5, x, y, w, h, r);
                let cov = (0.5 - sd).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_opaque(px, py, color, alpha * cov);
                }
            }
        }
    }

    pub fn stroke_round_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        thickness: f32,
        color: (u8, u8, u8),
        alpha: f32,
    ) {
        if w <= 0.0 || h <= 0.0 || thickness <= 0.0 || alpha <= 0.0 {
            return;
        }
        let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
        let x0 = ((x - 1.0).floor() as i32).max(0);
        let y0 = ((y - 1.0).floor() as i32).max(0);
        let x1 = ((x + w + 1.0).ceil() as i32).min(self.width);
        let y1 = ((y + h + 1.0).ceil() as i32).min(self.height);
        let inner_r = (r - thickness).max(0.0);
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
                let outer = sdf_round_rect(fx, fy, x, y, w, h, r);
                let inner = sdf_round_rect(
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
                    self.blend_opaque(px, py, color, alpha * cov);
                }
                px += 1;
            }
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, color: (u8, u8, u8), alpha: f32) {
        let x0 = ((cx - radius - 1.0).floor() as i32).max(0);
        let y0 = ((cy - radius - 1.0).floor() as i32).max(0);
        let x1 = ((cx + radius + 1.0).ceil() as i32).min(self.width);
        let y1 = ((cy + radius + 1.0).ceil() as i32).min(self.height);
        for py in y0..y1 {
            let dy = py as f32 + 0.5 - cy;
            for px in x0..x1 {
                let dx = px as f32 + 0.5 - cx;
                let sd = (dx * dx + dy * dy).sqrt() - radius;
                let cov = (0.5 - sd).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_opaque(px, py, color, alpha * cov);
                }
            }
        }
    }

    pub fn stroke_segment(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        thickness: f32,
        color: (u8, u8, u8),
        alpha: f32,
    ) {
        let pad = thickness * 0.5 + 1.5;
        let min_x = (x0.min(x1) - pad).floor() as i32;
        let max_x = (x0.max(x1) + pad).ceil() as i32;
        let min_y = (y0.min(y1) - pad).floor() as i32;
        let max_y = (y0.max(y1) + pad).ceil() as i32;
        let half = thickness * 0.5;
        let vx = x1 - x0;
        let vy = y1 - y0;
        let len2 = vx * vx + vy * vy;
        for py in min_y.max(0)..max_y.min(self.height) {
            let fy = py as f32 + 0.5;
            for px in min_x.max(0)..max_x.min(self.width) {
                let fx = px as f32 + 0.5;
                let t = if len2 <= 1e-6 {
                    0.0
                } else {
                    (((fx - x0) * vx + (fy - y0) * vy) / len2).clamp(0.0, 1.0)
                };
                let dx = fx - (x0 + t * vx);
                let dy = fy - (y0 + t * vy);
                let sd = (dx * dx + dy * dy).sqrt() - half;
                let cov = (0.5 - sd).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_opaque(px, py, color, alpha * cov);
                }
            }
        }
    }
}

#[inline]
pub fn sdf_round_rect(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let hx = (w * 0.5 - r).max(0.0);
    let hy = (h * 0.5 - r).max(0.0);
    let dx = (px - cx).abs() - hx;
    let dy = (py - cy).abs() - hy;
    let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
    let inside = dx.max(dy).min(0.0);
    outside + inside - r
}

// ---------------------------------------------------------------------------
// 零闪烁双缓冲 GDI DIB 画布
// ---------------------------------------------------------------------------

pub struct DibCanvas {
    screen_dc: HDC,
    mem_dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    pub surface: Surface,
}

impl DibCanvas {
    pub fn new(width: i32, height: i32) -> Option<Self> {
        let w = width.max(1);
        let h = height.max(1);
        unsafe {
            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            if mem_dc.0.is_null() {
                ReleaseDC(None, screen_dc);
                return None;
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut raw: *mut c_void = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(mem_dc), &info, DIB_RGB_COLORS, &mut raw, None, 0) else {
                let _ = DeleteDC(mem_dc);
                ReleaseDC(None, screen_dc);
                return None;
            };
            if raw.is_null() {
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
                let _ = DeleteDC(mem_dc);
                ReleaseDC(None, screen_dc);
                return None;
            }
            let old = SelectObject(mem_dc, HGDIOBJ(bitmap.0));
            Some(Self {
                screen_dc,
                mem_dc,
                bitmap,
                old,
                bits: raw as *mut u32,
                surface: Surface::new(w, h),
            })
        }
    }

    pub fn flush_pixels(&self) {
        if !self.bits.is_null() {
            unsafe {
                std::ptr::copy_nonoverlapping(self.surface.pixels.as_ptr(), self.bits, self.surface.pixels.len());
            }
        }
    }

    pub fn draw_text(&self, font: HFONT, text: &str, mut rect: RECT, color: (u8, u8, u8), flags: DRAW_TEXT_FORMAT) {
        if text.is_empty() {
            return;
        }
        unsafe {
            SelectObject(self.mem_dc, HGDIOBJ(font.0));
            SetBkMode(self.mem_dc, TRANSPARENT);
            SetTextColor(self.mem_dc, colorref(color));
            let mut buf: Vec<u16> = text.encode_utf16().collect();
            DrawTextW(self.mem_dc, &mut buf, &mut rect, flags | DT_NOPREFIX);
        }
    }

    pub fn measure_text(&self, font: HFONT, text: &str) -> (i32, i32) {
        if text.is_empty() {
            return (0, 0);
        }
        unsafe {
            SelectObject(self.mem_dc, HGDIOBJ(font.0));
            let mut buf: Vec<u16> = text.encode_utf16().collect();
            let mut rect = RECT::default();
            DrawTextW(
                self.mem_dc,
                &mut buf,
                &mut rect,
                DT_LEFT | DT_TOP | DT_SINGLELINE | DT_NOPREFIX | DT_CALCRECT,
            );
            (rect.right - rect.left, rect.bottom - rect.top)
        }
    }

    pub fn read_back_pixels(&mut self) {
        if !self.bits.is_null() {
            unsafe {
                std::ptr::copy_nonoverlapping(self.bits, self.surface.pixels.as_mut_ptr(), self.surface.pixels.len());
            }
        }
    }

    pub fn blit_to(&self, target: HDC, x: i32, y: i32) {
        unsafe {
            let _ = BitBlt(
                target,
                x,
                y,
                self.surface.width,
                self.surface.height,
                Some(self.mem_dc),
                0,
                0,
                SRCCOPY,
            );
        }
    }

    #[cfg(test)]
    pub fn preview_hdc(&self) -> HDC {
        self.mem_dc
    }

    /// 把一张 top-down 32bpp BGRA 位图缩放画到画布上（用于目标缩略图）。
    pub fn draw_bitmap(&self, x: i32, y: i32, w: i32, h: i32, pixels: &[u32], sw: i32, sh: i32) {
        if sw <= 0 || sh <= 0 || w <= 0 || h <= 0 || pixels.len() < (sw as usize) * (sh as usize) {
            return;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: sw,
                biHeight: -sh,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let _ = StretchDIBits(
                self.mem_dc,
                x,
                y,
                w,
                h,
                0,
                0,
                sw,
                sh,
                Some(pixels.as_ptr() as *const c_void),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
}

impl Drop for DibCanvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.mem_dc, self.old);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            let _ = DeleteDC(self.mem_dc);
            ReleaseDC(None, self.screen_dc);
        }
    }
}

// ---------------------------------------------------------------------------
// 单色线性图标（1.5px 描边风格）
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphKind {
    General,
    Hotkey,
    Media,
    Frame,
    Monitor,
    Window,
    TargetAsk,
    TargetLast,
    Camera,
    Info,
}

pub fn draw_glyph(s: &mut Surface, kind: GlyphKind, cx: f32, cy: f32, box_size: f32, color: (u8, u8, u8), scale: f32) {
    let t = (1.45 * scale).max(1.2);
    let u = box_size * 0.5;
    match kind {
        GlyphKind::General => {
            // 文件夹轮廓
            s.stroke_round_rect(cx - u * 0.85, cy - u * 0.62, u * 1.7, u * 1.24, 2.2 * scale, t, color, 1.0);
            s.stroke_segment(cx - u * 0.82, cy - u * 0.22, cx + u * 0.82, cy - u * 0.22, t * 0.85, color, 0.85);
            s.stroke_segment(cx - u * 0.82, cy - u * 0.62, cx - u * 0.2, cy - u * 0.62, t, color, 1.0);
        }
        GlyphKind::Hotkey => {
            // 键盘按键框 + 内点
            s.stroke_round_rect(cx - u * 0.88, cy - u * 0.62, u * 1.76, u * 1.24, 2.5 * scale, t, color, 1.0);
            s.stroke_segment(cx - u * 0.42, cy + u * 0.22, cx + u * 0.42, cy + u * 0.22, t, color, 0.95);
            s.fill_circle(cx - u * 0.36, cy - u * 0.14, 1.1 * scale, color, 0.95);
            s.fill_circle(cx, cy - u * 0.14, 1.1 * scale, color, 0.95);
            s.fill_circle(cx + u * 0.36, cy - u * 0.14, 1.1 * scale, color, 0.95);
        }
        GlyphKind::Media => {
            // 显示器/波形组合：外框 + 内部音量波形竖线
            s.stroke_round_rect(cx - u * 0.86, cy - u * 0.66, u * 1.72, u * 1.32, 2.5 * scale, t, color, 1.0);
            s.stroke_segment(cx - u * 0.32, cy - u * 0.2, cx - u * 0.32, cy + u * 0.2, t, color, 0.95);
            s.stroke_segment(cx, cy - u * 0.34, cx, cy + u * 0.34, t, color, 0.95);
            s.stroke_segment(cx + u * 0.32, cy - u * 0.16, cx + u * 0.32, cy + u * 0.16, t, color, 0.95);
        }
        GlyphKind::Frame => {
            // 相机取景四角 + 中心录制点
            let a = u * 0.82;
            let l = u * 0.44;
            s.stroke_segment(cx - a, cy - a, cx - a + l, cy - a, t, color, 1.0);
            s.stroke_segment(cx - a, cy - a, cx - a, cy - a + l, t, color, 1.0);
            s.stroke_segment(cx + a - l, cy - a, cx + a, cy - a, t, color, 1.0);
            s.stroke_segment(cx + a, cy - a, cx + a, cy - a + l, t, color, 1.0);
            s.stroke_segment(cx - a, cy + a, cx - a + l, cy + a, t, color, 1.0);
            s.stroke_segment(cx - a, cy + a - l, cx - a, cy + a, t, color, 1.0);
            s.stroke_segment(cx + a - l, cy + a, cx + a, cy + a, t, color, 1.0);
            s.stroke_segment(cx + a, cy + a - l, cx + a, cy + a, t, color, 1.0);
            s.fill_circle(cx, cy, 2.1 * scale, color, 1.0);
        }
        GlyphKind::Monitor => {
            s.stroke_round_rect(cx - u * 0.88, cy - u * 0.68, u * 1.76, u * 1.12, 2.2 * scale, t, color, 1.0);
            s.stroke_segment(cx, cy + u * 0.44, cx, cy + u * 0.72, t, color, 1.0);
            s.stroke_segment(cx - u * 0.42, cy + u * 0.74, cx + u * 0.42, cy + u * 0.74, t, color, 1.0);
        }
        GlyphKind::Window => {
            s.stroke_round_rect(cx - u * 0.86, cy - u * 0.68, u * 1.72, u * 1.36, 2.2 * scale, t, color, 1.0);
            s.stroke_segment(cx - u * 0.82, cy - u * 0.28, cx + u * 0.82, cy - u * 0.28, t * 0.9, color, 0.9);
        }
        GlyphKind::TargetAsk => {
            // 虚线/框选角标
            s.stroke_round_rect(cx - u * 0.76, cy - u * 0.76, u * 1.52, u * 1.52, 2.2 * scale, t, color, 1.0);
            s.stroke_segment(cx - u * 0.34, cy, cx + u * 0.34, cy, t, color, 0.95);
            s.stroke_segment(cx, cy - u * 0.34, cx, cy + u * 0.34, t, color, 0.95);
        }
        GlyphKind::TargetLast => {
            // 时钟/回溯圆环
            s.stroke_round_rect(cx - u * 0.78, cy - u * 0.78, u * 1.56, u * 1.56, u * 0.78, t, color, 1.0);
            s.stroke_segment(cx, cy - u * 0.36, cx, cy + u * 0.04, t, color, 1.0);
            s.stroke_segment(cx, cy + u * 0.04, cx + u * 0.28, cy + u * 0.22, t, color, 1.0);
        }
        GlyphKind::Camera => {
            // 摄像机机身 + 顶部取景凸起 + 圆形镜头
            s.stroke_round_rect(cx - u * 0.9, cy - u * 0.5, u * 1.8, u * 1.02, 2.4 * scale, t, color, 1.0);
            s.stroke_segment(cx - u * 0.3, cy - u * 0.5, cx - u * 0.15, cy - u * 0.82, t, color, 1.0);
            s.stroke_segment(cx - u * 0.15, cy - u * 0.82, cx + u * 0.22, cy - u * 0.82, t, color, 1.0);
            s.stroke_segment(cx + u * 0.22, cy - u * 0.82, cx + u * 0.37, cy - u * 0.5, t, color, 1.0);
            s.stroke_round_rect(cx - u * 0.3, cy - u * 0.27, u * 0.6, u * 0.54, u * 0.3, t, color, 1.0);
        }
        GlyphKind::Info => {
            // 圆圈里的感叹号
            s.stroke_round_rect(cx - u * 0.82, cy - u * 0.82, u * 1.64, u * 1.64, u * 0.82, t, color, 1.0);
            s.stroke_segment(cx, cy - u * 0.34, cx, cy + u * 0.12, t, color, 1.0);
            s.fill_circle(cx, cy + u * 0.42, 1.1 * scale, color, 1.0);
        }
    }
}

// ---------------------------------------------------------------------------
// 品牌图标生成（托盘与窗口标题栏共用）
// ---------------------------------------------------------------------------

pub fn render_brand_pixels(size: i32, dot: (u8, u8, u8), inverted: bool) -> Surface {
    let mut s = Surface::new(size, size);
    s.clear_transparent();
    let sub = 2i32;
    let sc = size as f32 / 64.0;
    let stroke = 5.0 * sc;
    let white = (255u8, 255u8, 255u8);
    // 默认红底白框白点；反色版（录制中）白底红框红点，托盘里一眼能分出在不在录
    let (bg, fg) = if inverted { (white, dot) } else { (dot, white) };
    for py in 0..size {
        for px in 0..size {
            let mut ar = 0.0f32;
            let mut ag = 0.0f32;
            let mut ab = 0.0f32;
            let mut aa = 0.0f32;
            for sy in 0..sub {
                for sx in 0..sub {
                    let fx = px as f32 + (sx as f32 + 0.5) / sub as f32;
                    let fy = py as f32 + (sy as f32 + 0.5) / sub as f32;
                    let mut cr = 0.0f32;
                    let mut cg = 0.0f32;
                    let mut cb = 0.0f32;
                    let mut ca = 0.0f32;

                    let d_bg = sdf_round_rect(fx, fy, 0.0 * sc, 0.0 * sc, 64.0 * sc, 64.0 * sc, 16.0 * sc);
                    let cov_bg = (0.5 - d_bg).clamp(0.0, 1.0);
                    if cov_bg > 0.0 {
                        cr = bg.0 as f32;
                        cg = bg.1 as f32;
                        cb = bg.2 as f32;
                        ca = cov_bg;
                    }

                    let outer = sdf_round_rect(fx, fy, 13.0 * sc, 13.0 * sc, 38.0 * sc, 38.0 * sc, 7.0 * sc);
                    let inner = sdf_round_rect(
                        fx,
                        fy,
                        13.0 * sc + stroke,
                        13.0 * sc + stroke,
                        38.0 * sc - 2.0 * stroke,
                        38.0 * sc - 2.0 * stroke,
                        (7.0 * sc - stroke).max(1.0),
                    );
                    let cov_f = ((0.5 - outer).clamp(0.0, 1.0) - (0.5 - inner).clamp(0.0, 1.0)).clamp(0.0, 1.0);
                    if cov_f > 0.0 {
                        let inv = 1.0 - cov_f;
                        let out_a = cov_f + ca * inv;
                        if out_a > 1e-6 {
                            cr = (fg.0 as f32 * cov_f + cr * ca * inv) / out_a;
                            cg = (fg.1 as f32 * cov_f + cg * ca * inv) / out_a;
                            cb = (fg.2 as f32 * cov_f + cb * ca * inv) / out_a;
                            ca = out_a;
                        }
                    }

                    let dx = fx - 32.0 * sc;
                    let dy = fy - 32.0 * sc;
                    let d_dot = (dx * dx + dy * dy).sqrt() - 8.5 * sc;
                    let cov_d = (0.5 - d_dot).clamp(0.0, 1.0);
                    if cov_d > 0.0 {
                        let inv = 1.0 - cov_d;
                        let out_a = cov_d + ca * inv;
                        if out_a > 1e-6 {
                            cr = (fg.0 as f32 * cov_d + cr * ca * inv) / out_a;
                            cg = (fg.1 as f32 * cov_d + cg * ca * inv) / out_a;
                            cb = (fg.2 as f32 * cov_d + cb * ca * inv) / out_a;
                            ca = out_a;
                        }
                    }

                    ar += cr * ca;
                    ag += cg * ca;
                    ab += cb * ca;
                    aa += ca;
                }
            }
            let n = (sub * sub) as f32;
            let a = (aa / n).clamp(0.0, 1.0);
            if a > 0.002 {
                let r = (ar / n).round().clamp(0.0, 255.0) as u32;
                let g = (ag / n).round().clamp(0.0, 255.0) as u32;
                let b = (ab / n).round().clamp(0.0, 255.0) as u32;
                let a8 = (a * 255.0).round().clamp(0.0, 255.0) as u32;
                s.pixels[(py * size + px) as usize] = (a8 << 24) | (r << 16) | (g << 8) | b;
            }
        }
    }
    s
}

pub fn create_brand_icon(size: i32, dot: (u8, u8, u8), inverted: bool) -> HICON {
    let size = size.clamp(16, 128);
    let surface = render_brand_pixels(size, dot, inverted);
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(color_bmp) = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            return HICON::default();
        };
        if !bits.is_null() {
            std::ptr::copy_nonoverlapping(surface.pixels.as_ptr(), bits as *mut u32, surface.pixels.len());
        }
        let mask_bmp = CreateBitmap(size, size, 1, 1, None);
        let icon_info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let icon = CreateIconIndirect(&icon_info).unwrap_or_default();
        let _ = DeleteObject(HGDIOBJ(color_bmp.0));
        let _ = DeleteObject(HGDIOBJ(mask_bmp.0));
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        icon
    }
}

pub struct TrayIcons {
    pub idle: HICON,
    pub countdown: HICON,
    pub recording: HICON,
    pub paused: HICON,
}

impl TrayIcons {
    pub fn new(size: i32) -> Self {
        Self {
            idle: create_brand_icon(size, BRAND_IDLE, false),
            countdown: create_brand_icon(size, COUNT, false),
            recording: create_brand_icon(size, REC, true),
            paused: create_brand_icon(size, PAUSE, false),
        }
    }
}

impl Drop for TrayIcons {
    fn drop(&mut self) {
        unsafe {
            for icon in [self.idle, self.countdown, self.recording, self.paused] {
                if !icon.0.is_null() {
                    let _ = DestroyIcon(icon);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 自绘现代控件
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub enum ButtonStyle {
    Primary,
    Secondary,
    PillToggle { active: bool },
    NavItem { active: bool, glyph: GlyphKind },
    Ghost,
}

pub fn draw_button(
    hdc: HDC,
    rect: RECT,
    text: &str,
    font: HFONT,
    style: ButtonStyle,
    hovered: bool,
    pressed: bool,
    disabled: bool,
    focused: bool,
    parent_bg: (u8, u8, u8),
    scale: f32,
) {
    let w = (rect.right - rect.left).max(1);
    let h = (rect.bottom - rect.top).max(1);
    let Some(mut canvas) = DibCanvas::new(w, h) else { return };
    canvas.surface.fill(parent_bg);

    let s = scale.max(1.0);
    let r = 8.0 * s;
    let pad_rect_x = 0.5;
    let pad_rect_y = 0.5;
    let rw = (w as f32 - 1.0).max(1.0);
    let rh = (h as f32 - 1.0).max(1.0);

    match style {
        ButtonStyle::Primary => {
            let bg = if disabled {
                TOGGLE_OFF
            } else if pressed {
                PRIMARY_PRESSED
            } else if hovered {
                PRIMARY_HOVER
            } else {
                PRIMARY_BG
            };
            canvas.surface.fill_round_rect(pad_rect_x, pad_rect_y, rw, rh, r, bg, 1.0);
            if focused && !disabled {
                canvas.surface.stroke_round_rect(1.5, 1.5, w as f32 - 3.0, h as f32 - 3.0, r - 1.0, 1.5 * s, ACCENT, 0.85);
            }
            canvas.flush_pixels();
            canvas.draw_text(
                font,
                text,
                RECT { left: 8, top: 0, right: w - 8, bottom: h },
                if disabled { INK_SUB } else { PRIMARY_TEXT },
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
        ButtonStyle::Secondary => {
            let bg = if disabled {
                INPUT_DISABLED
            } else if pressed {
                HOVER
            } else if hovered {
                CANVAS
            } else {
                INPUT
            };
            let border = if focused && !disabled { ACCENT } else { BORDER_STRONG };
            canvas.surface.fill_round_rect(pad_rect_x, pad_rect_y, rw, rh, r, bg, 1.0);
            canvas.surface.stroke_round_rect(pad_rect_x, pad_rect_y, rw, rh, r, 1.0 * s, border, 1.0);
            canvas.flush_pixels();
            canvas.draw_text(
                font,
                text,
                RECT { left: 8, top: 0, right: w - 8, bottom: h },
                if disabled { INK_DISABLED } else { INK },
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
        ButtonStyle::PillToggle { active } => {
            let bg = if disabled {
                INPUT_DISABLED
            } else if active {
                if pressed {
                    ACCENT_SOFT
                } else if hovered {
                    ACCENT_SOFT
                } else {
                    SELECTED_BG
                }
            } else if pressed {
                HOVER
            } else if hovered {
                CARD_ALT
            } else {
                INPUT
            };
            let border = if active {
                ACCENT
            } else if focused {
                ACCENT
            } else {
                BORDER_STRONG
            };
            let fg = if disabled {
                INK_DISABLED
            } else if active {
                ACCENT_DEEP
            } else {
                INK_MUTED
            };
            canvas.surface.fill_round_rect(pad_rect_x, pad_rect_y, rw, rh, 8.0 * s, bg, 1.0);
            canvas.surface.stroke_round_rect(pad_rect_x, pad_rect_y, rw, rh, 8.0 * s, 1.0 * s, border, 1.0);
            canvas.flush_pixels();
            canvas.draw_text(
                font,
                text,
                RECT { left: 4, top: 0, right: w - 4, bottom: h },
                fg,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
        ButtonStyle::NavItem { active, glyph } => {
            let bg = if active {
                SELECTED_BG
            } else if pressed {
                HOVER
            } else if hovered {
                HOVER
            } else {
                SIDEBAR
            };
            if active || hovered || pressed {
                canvas.surface.fill_round_rect(0.0, 0.0, w as f32, h as f32, 8.0 * s, bg, 1.0);
            }
            if active {
                canvas.surface.stroke_round_rect(0.5, 0.5, w as f32 - 1.0, h as f32 - 1.0, 8.0 * s, 1.0, BORDER, 0.9);
                canvas.surface.fill_round_rect(4.0 * s, 8.0 * s, 3.0 * s, h as f32 - 16.0 * s, 1.5 * s, ACCENT, 1.0);
            }
            if focused {
                canvas.surface.stroke_round_rect(1.0, 1.0, w as f32 - 2.0, h as f32 - 2.0, 8.0 * s, 1.2 * s, ACCENT, 0.7);
            }
            let icon_color = if active { ACCENT } else { INK_SUB };
            draw_glyph(&mut canvas.surface, glyph, 22.0 * s, h as f32 * 0.5, 14.0 * s, icon_color, s);
            canvas.flush_pixels();
            canvas.draw_text(
                font,
                text,
                RECT { left: (38.0 * s) as i32, top: 0, right: w - (8.0 * s) as i32, bottom: h },
                if active { INK } else { INK_MUTED },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }
        ButtonStyle::Ghost => {
            let bg = if pressed { HOVER } else if hovered { CARD_ALT } else { parent_bg };
            canvas.surface.fill_round_rect(0.0, 0.0, w as f32, h as f32, 7.0 * s, bg, 1.0);
            if focused && !disabled {
                canvas.surface.stroke_round_rect(1.0, 1.0, w as f32 - 2.0, h as f32 - 2.0, 7.0 * s, 1.2 * s, ACCENT, 0.8);
            }
            canvas.flush_pixels();
            canvas.draw_text(
                font,
                text,
                RECT { left: 0, top: 0, right: w, bottom: h },
                if disabled { INK_DISABLED } else if hovered { INK } else { INK_SUB },
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
    }

    canvas.blit_to(hdc, rect.left, rect.top);
}

pub fn draw_toggle(
    hdc: HDC,
    rect: RECT,
    _checked: bool,
    hovered: bool,
    disabled: bool,
    focused: bool,
    parent_bg: (u8, u8, u8),
    scale: f32,
    progress: f32,
) {
    let w = (rect.right - rect.left).max(1);
    let h = (rect.bottom - rect.top).max(1);
    let Some(mut canvas) = DibCanvas::new(w, h) else { return };
    canvas.surface.fill(parent_bg);

    let s = scale.max(1.0);
    let track_w = 40.0 * s;
    let track_h = 22.0 * s;
    let tx = ((w as f32 - track_w) * 0.5).max(1.0);
    let ty = ((h as f32 - track_h) * 0.5).max(1.0);
    let tr = track_h * 0.5;

    let t = progress.clamp(0.0, 1.0);
    let on_color = if disabled { TOGGLE_OFF } else if hovered { ACCENT_DEEP } else { ACCENT };
    let off_color = if disabled { INPUT_DISABLED } else if hovered { TOGGLE_OFF } else { TOGGLE_OFF };
    let track_color = (
        (off_color.0 as f32 + (on_color.0 as f32 - off_color.0 as f32) * t).round() as u8,
        (off_color.1 as f32 + (on_color.1 as f32 - off_color.1 as f32) * t).round() as u8,
        (off_color.2 as f32 + (on_color.2 as f32 - off_color.2 as f32) * t).round() as u8,
    );

    canvas.surface.fill_round_rect(tx, ty, track_w, track_h, tr, track_color, 1.0);
    if focused && !disabled {
        canvas.surface.stroke_round_rect(tx - 2.0, ty - 2.0, track_w + 4.0, track_h + 4.0, tr + 2.0, 1.4 * s, ACCENT, 0.85);
    }

    let knob_r = 8.0 * s;
    let left = tx + 3.0 * s + knob_r;
    let right = tx + track_w - 3.0 * s - knob_r;
    let knob_cx = left + (right - left) * t;
    let knob_cy = ty + track_h * 0.5;
    let knob_color = if disabled { INPUT_DISABLED } else { INPUT };
    canvas.surface.fill_circle(knob_cx, knob_cy + 0.6 * s, knob_r + 0.4 * s, INK_SUB, 0.16);
    canvas.surface.fill_circle(knob_cx, knob_cy, knob_r, knob_color, 1.0);

    canvas.flush_pixels();
    canvas.blit_to(hdc, rect.left, rect.top);
}

pub fn draw_target_card(
    hdc: HDC,
    rect: RECT,
    glyph: GlyphKind,
    title: &str,
    subtitle: &str,
    font_title: HFONT,
    font_sub: HFONT,
    active: bool,
    hovered: bool,
    pressed: bool,
    focused: bool,
    parent_bg: (u8, u8, u8),
    scale: f32,
) {
    let w = (rect.right - rect.left).max(1);
    let h = (rect.bottom - rect.top).max(1);
    let Some(mut canvas) = DibCanvas::new(w, h) else { return };
    canvas.surface.fill(parent_bg);

    let s = scale.max(1.0);
    let r = 8.0 * s;
    let bg = if active {
        if pressed { (212, 225, 238) } else { SELECTED_BG }
    } else if pressed {
        HOVER
    } else if hovered {
        CARD_ALT
    } else {
        INPUT
    };
    let border = if active || focused { ACCENT } else { BORDER_STRONG };
    let bw = if active { 1.6 * s } else { 1.0 * s };
    canvas.surface.fill_round_rect(0.5, 0.5, w as f32 - 1.0, h as f32 - 1.0, r, bg, 1.0);
    canvas.surface.stroke_round_rect(0.5, 0.5, w as f32 - 1.0, h as f32 - 1.0, r, bw, border, 1.0);

    let icon_color = if active { ACCENT } else { INK_SUB };
    draw_glyph(&mut canvas.surface, glyph, w as f32 * 0.5, 20.0 * s, 16.0 * s, icon_color, s);

    canvas.flush_pixels();
    canvas.draw_text(
        font_title,
        title,
        RECT { left: (6.0 * s) as i32, top: (32.0 * s) as i32, right: w - (6.0 * s) as i32, bottom: (52.0 * s) as i32 },
        if active { ACCENT_DEEP } else { INK },
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
    canvas.draw_text(
        font_sub,
        subtitle,
        RECT { left: (6.0 * s) as i32, top: (50.0 * s) as i32, right: w - (6.0 * s) as i32, bottom: h - (6.0 * s) as i32 },
        INK_SUB,
        DT_CENTER | DT_TOP | DT_WORDBREAK | DT_END_ELLIPSIS,
    );

    canvas.blit_to(hdc, rect.left, rect.top);
}

#[cfg(test)]
pub fn save_surface_bmp(path: &std::path::Path, surface: &Surface) -> std::io::Result<()> {
    use std::io::Write;
    let w = surface.width;
    let h = surface.height;
    let row_stride = ((w * 3 + 3) / 4) * 4;
    let pixel_bytes = (row_stride * h) as u32;
    let file_size = 54 + pixel_bytes;
    let mut out = Vec::with_capacity(file_size as usize);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&[0u8; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&(-h).to_le_bytes()); // top-down
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&pixel_bytes.to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);
    let pad = (row_stride - w * 3) as usize;
    for y in 0..h {
        let row = (y * w) as usize;
        for x in 0..w {
            let p = surface.pixels[row + x as usize];
            out.push((p & 0xFF) as u8);
            out.push(((p >> 8) & 0xFF) as u8);
            out.push(((p >> 16) & 0xFF) as u8);
        }
        for _ in 0..pad {
            out.push(0);
        }
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::File::create(path)?;
    file.write_all(&out)
}
