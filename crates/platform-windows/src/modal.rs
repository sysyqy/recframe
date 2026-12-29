//! RECFrame 自绘模态框：替代原生 MessageBoxW，保持与设置页同一套暖色令牌。

use std::ffi::c_void;
use std::sync::Mutex;
use std::time::Instant;

use recframe_core::log;
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, HBRUSH, HFONT, HGDIOBJ, PAINTSTRUCT, DT_CENTER,
    DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_TOP, DT_VCENTER, DT_WORDBREAK,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetSystemMetrics, HWND_TOP, HWND_TOPMOST, IDC_ARROW, IDC_HAND, IsWindowVisible, KillTimer, LoadCursorW,
    RegisterClassExW, SetCursor, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, SystemParametersInfoW,
    TranslateMessage, MSG, SM_CXSCREEN, SM_CYSCREEN, SPI_GETCLIENTAREAANIMATION, SW_SHOW,
    WINDOW_EX_STYLE, WNDCLASSEXW, WS_CHILD, WS_EX_TOOLWINDOW, WS_POPUP,
    WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_PAINT, WM_TIMER,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
};

use crate::ui::{self, DibCanvas};
use crate::win::wide;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalRole {
    Primary,
    Secondary,
}

#[derive(Clone, Debug)]
pub struct ModalAction {
    pub label: String,
    pub role: ModalRole,
}

impl ModalAction {
    pub fn new(label: &str, role: ModalRole) -> Self {
        Self { label: label.to_string(), role }
    }
}

struct ModalFonts {
    title: HFONT,
    body: HFONT,
    button: HFONT,
}

impl Drop for ModalFonts {
    fn drop(&mut self) {
        unsafe {
            for font in [self.title, self.body, self.button] {
                if !font.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(font.0));
                }
            }
        }
    }
}

unsafe impl Send for ModalState {}

struct ModalState {
    hwnd: isize,
    title: String,
    body: String,
    actions: Vec<ModalAction>,
    rects: Vec<RECT>,
    hover: Option<usize>,
    choice: Option<usize>,
    default: usize,
    cancel: usize,
    fonts: ModalFonts,
    /// 设置窗内弹窗的背景底图：与父窗客户区同尺寸的 BGRA 像素，绘制时压暗后铺在卡片下面。
    backdrop: Option<Vec<u32>>,
    /// 空间景深进场进度（0.0 -> 1.0），设置窗子弹窗启用，独立弹窗直接为 1.0。
    anim: f32,
    last_tick: Instant,
}

static MODAL: Mutex<Option<ModalState>> = Mutex::new(None);
static MODAL_BRUSH: std::sync::OnceLock<isize> = std::sync::OnceLock::new();
const MODAL_CLASS: &str = "RECFrameModal";
const MODAL_TIMER_ID: usize = 201;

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

fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let u = 1.0 - t;
    1.0 - u * u * u
}

pub fn is_open() -> bool {
    MODAL.lock().map(|guard| guard.is_some()).unwrap_or(false)
}

pub fn show(parent: HWND, title: &str, body: &str, actions: &[ModalAction], default: usize, cancel: usize) -> usize {
    if actions.is_empty() {
        return cancel;
    }
    let default = default.min(actions.len() - 1);
    let cancel = cancel.min(actions.len() - 1);
    unsafe {
        let module = GetModuleHandleW(None).unwrap_or_default();
        let class = wide(MODAL_CLASS);
        let cursor = LoadCursorW(None, windows::Win32::UI::WindowsAndMessaging::IDC_ARROW).unwrap_or_default();
        let raw_brush = MODAL_BRUSH.get_or_init(|| { CreateSolidBrush(ui::colorref((20, 20, 19))).0 as isize });
        let brush = HBRUSH(*raw_brush as *mut core::ffi::c_void);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(modal_proc),
            hInstance: HINSTANCE(module.0),
            hCursor: cursor,
            hbrBackground: brush,
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);

        // 防重入：已有弹窗时直接返回，不叠加第二个窗口，避免连续点击频闪。
        if MODAL.lock().map(|g| g.is_some()).unwrap_or(false) {
            return 0;
        }
        // 设置窗可见时把模态框做成它的子窗口；托盘隐藏消息窗（父窗不可见、客户区为 0）时
        // 必须退回独立弹窗，否则模态框会挂在隐形窗上，用户看不见还卡住后续所有弹窗。
        let mut parent_bounds = RECT::default();
        let _ = GetClientRect(parent, &mut parent_bounds);
        let child_of_visible = !parent.0.is_null()
            && IsWindowVisible(parent).as_bool()
            && parent_bounds.right > 0
            && parent_bounds.bottom > 0;
        let dpi = if child_of_visible { GetDpiForWindow(parent) } else { GetDpiForSystem() }.max(96) as i32;
        let fonts = ModalFonts {
            title: ui::make_font_face_cleartype(dpi, 18.0, 600, ui::FONT_SERIF),
            body: ui::make_font_face_cleartype(dpi, 14.0, 400, ui::FONT_SERIF),
            button: ui::make_font_face_cleartype(dpi, 13.0, 500, ui::FONT_SERIF),
        };
        let backdrop = if child_of_visible && crate::settings_ui::window() == Some(parent) {
            crate::settings_ui::modal_backdrop(
                parent_bounds.right - parent_bounds.left,
                parent_bounds.bottom - parent_bounds.top,
            )
        } else {
            None
        };
        let animate = child_of_visible && !reduce_motion();
        let state = ModalState {
            hwnd: 0,
            title: title.to_string(),
            body: body.to_string(),
            actions: actions.to_vec(),
            rects: Vec::new(),
            hover: None,
            choice: None,
            default,
            cancel,
            fonts,
            backdrop,
            anim: if animate { 0.0 } else { 1.0 },
            last_tick: Instant::now(),
        };
        if MODAL.lock().ok().as_mut().and_then(|guard| guard.replace(state)).is_some() {
            log::warn("已有一个 RECFrame 模态框未关闭");
        }

        let title_wide = wide(title);
        let hwnd = match CreateWindowExW(
            if child_of_visible { WINDOW_EX_STYLE(0) } else { WS_EX_TOOLWINDOW },
            PCWSTR(class.as_ptr()),
            PCWSTR(title_wide.as_ptr()),
            if child_of_visible { WS_CHILD } else { WS_POPUP },
            0,
            0,
            0,
            0,
            if child_of_visible { Some(parent) } else { None },
            None,
            Some(HINSTANCE(module.0)),
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(err) => {
                log::error(format!("创建模态框失败：{err}"));
                let _ = MODAL.lock().ok().and_then(|mut guard| guard.take());
                return cancel;
            }
        };

        if child_of_visible {
            // 子窗口按父窗客户区定位，避免顶层 WS_POPUP 在 DWM 首帧产生白面。
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                parent_bounds.right - parent_bounds.left,
                parent_bounds.bottom - parent_bounds.top,
                SWP_NOZORDER,
            );
        } else {
            let s = (dpi as f32 / 96.0).max(1.0);
            let w = (440.0 * s).round() as i32;
            let h = (220.0 * s).round() as i32;
            let x = ((GetSystemMetrics(SM_CXSCREEN) - w) / 2).max(0);
            let y = ((GetSystemMetrics(SM_CYSCREEN) - h) / 2).max(0);
            let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER);
        }
        if let Ok(mut guard) = MODAL.lock() {
            if let Some(state) = guard.as_mut() {
                state.hwnd = hwnd.0 as isize;
            }
        }
        let _ = SetCursor(Some(cursor));
        let _ = ShowWindow(hwnd, SW_SHOW);
        if animate {
            let _ = SetTimer(Some(hwnd), MODAL_TIMER_ID, 16, None);
        }
        // 新建子窗口默认可能落在原生 EDIT 等兄弟窗口下方，显式置顶，避免弹窗被输入框穿过去。
        if child_of_visible {
            let _ = SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        } else {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));

        let mut msg = MSG::default();
        while MODAL.lock().ok().and_then(|guard| guard.as_ref().and_then(|state| state.choice)).is_none() {
            if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                break;
            }
            _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let choice = MODAL.lock().ok().and_then(|guard| guard.as_ref().and_then(|state| state.choice)).unwrap_or(cancel);
        let _ = DestroyWindow(hwnd);
        if child_of_visible {
            let _ = SetForegroundWindow(parent);
        }
        let _ = SetCursor(Some(LoadCursorW(None, windows::Win32::UI::WindowsAndMessaging::IDC_ARROW).unwrap_or_default()));
        let _ = MODAL.lock().ok().and_then(|mut guard| guard.take());
        choice
    }
}

unsafe extern "system" fn modal_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_ERASEBKGND => LRESULT(1),
        WM_TIMER => {
            if wparam.0 == MODAL_TIMER_ID {
                let mut done = true;
                if let Ok(mut guard) = MODAL.lock() {
                    if let Some(state) = guard.as_mut() {
                        let now = Instant::now();
                        let dt_s = now.saturating_duration_since(state.last_tick).as_secs_f32().clamp(0.004, 0.04);
                        state.last_tick = now;
                        let factor = 1.0 - (-24.0 * dt_s).exp();
                        state.anim += (1.0 - state.anim) * factor;
                        if state.anim >= 0.995 {
                            state.anim = 1.0;
                        } else {
                            done = false;
                        }
                    }
                }
                if done {
                    let _ = KillTimer(Some(hwnd), MODAL_TIMER_ID);
                }
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_PAINT => paint_modal(hwnd),
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut changed = false;
            let mut over_btn = false;
            if let Ok(mut guard) = MODAL.lock() {
                if let Some(state) = guard.as_mut() {
                    let hit = state.rects.iter().position(|rect| x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom);
                    over_btn = hit.is_some();
                    if state.hover != hit {
                        state.hover = hit;
                        changed = true;
                    }
                }
            }
            if let Ok(cur) = LoadCursorW(None, if over_btn { IDC_HAND } else { IDC_ARROW }) {
                let _ = SetCursor(Some(cur));
            }
            if changed {
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let hit = MODAL.lock().ok().and_then(|guard| {
                guard.as_ref().and_then(|state| {
                    state.rects.iter().position(|rect| x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom)
                })
            });
            if let Some(index) = hit {
                if let Ok(mut guard) = MODAL.lock() {
                    if let Some(state) = guard.as_mut() {
                        state.choice = Some(index);
                    }
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u32;
            let index = if vk == VK_ESCAPE.0 as u32 {
                MODAL.lock().ok().and_then(|g| g.as_ref().map(|s| s.cancel)).unwrap_or(0)
            } else if vk == VK_RETURN.0 as u32 {
                MODAL.lock().ok().and_then(|g| g.as_ref().map(|s| s.default)).unwrap_or(0)
            } else {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            };
            if let Ok(mut guard) = MODAL.lock() {
                if let Some(state) = guard.as_mut() {
                    state.choice = Some(index);
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            if let Ok(mut guard) = MODAL.lock() {
                if let Some(state) = guard.as_mut() {
                    state.choice = Some(state.cancel);
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), MODAL_TIMER_ID);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn dim_color(src: (u8, u8, u8), alpha: f32) -> (u8, u8, u8) {
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    (
        (src.0 as f32 * inv + 20.0 * a).round() as u8,
        (src.1 as f32 * inv + 20.0 * a).round() as u8,
        (src.2 as f32 * inv + 19.0 * a).round() as u8,
    )
}

fn dim_pixel(src: u32, alpha: f32) -> u32 {
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    let r = (((src >> 16) & 0xFF) as f32 * inv + 20.0 * a).round().clamp(0.0, 255.0) as u32;
    let g = (((src >> 8) & 0xFF) as f32 * inv + 20.0 * a).round().clamp(0.0, 255.0) as u32;
    let b = ((src & 0xFF) as f32 * inv + 19.0 * a).round().clamp(0.0, 255.0) as u32;
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

unsafe fn paint_modal(hwnd: HWND) -> LRESULT {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut client = RECT::default();
    let _ = GetClientRect(hwnd, &mut client);
    let w = client.right - client.left;
    let h = client.bottom - client.top;
    let Some(mut canvas) = DibCanvas::new(w, h) else {
        let _ = EndPaint(hwnd, &mut ps);
        return LRESULT(0);
    };
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let s = (dpi as f32 / 96.0).max(1.0);

    let mut guard = match MODAL.lock() {
        Ok(guard) => guard,
        Err(_) => {
            let _ = EndPaint(hwnd, &mut ps);
            return LRESULT(0);
        }
    };
    let Some(state) = guard.as_mut() else {
        let _ = EndPaint(hwnd, &mut ps);
        return LRESULT(0);
    };

    // 空间景深进场：底层页面按 1.0 -> 0.96 微缩并叠加 34% 暗色遮罩，卡片轻柔浮现。
    let eased = ease_out_cubic(state.anim);
    let dim_alpha = 0.34 * eased;
    let bg_ok = state
        .backdrop
        .as_ref()
        .map(|bg| bg.len() == (w.max(1) as usize) * (h.max(1) as usize))
        .unwrap_or(false);
    if bg_ok {
        let bg = state.backdrop.as_ref().unwrap();
        let bg_scale = 1.0 - 0.04 * eased;
        let base_col = dim_pixel(ui::pack_opaque(ui::CANVAS), dim_alpha);
        if (bg_scale - 1.0).abs() < 0.001 {
            for (dst, src) in canvas.surface.pixels.iter_mut().zip(bg.iter()) {
                *dst = dim_pixel(*src, dim_alpha);
            }
        } else {
            let cx = w as f32 * 0.5;
            let cy = h as f32 * 0.5;
            let inv_scale = 1.0 / bg_scale;
            for py in 0..h {
                let sy = ((py as f32 - cy) * inv_scale + cy).round() as i32;
                if sy < 0 || sy >= h {
                    let row = (py * w) as usize;
                    canvas.surface.pixels[row..row + w as usize].fill(base_col);
                    continue;
                }
                for px in 0..w {
                    let sx = ((px as f32 - cx) * inv_scale + cx).round() as i32;
                    let dst = (py * w + px) as usize;
                    if sx >= 0 && sx < w {
                        canvas.surface.pixels[dst] = dim_pixel(bg[(sy * w + sx) as usize], dim_alpha);
                    } else {
                        canvas.surface.pixels[dst] = base_col;
                    }
                }
            }
        }
    } else {
        canvas.surface.fill(dim_color(ui::CANVAS, dim_alpha));
    }

    let pad = (24.0 * s).round() as i32;
    let card_w = ((440.0 * s).round() as i32).min((w - 24).max(240));
    let inner_w = (card_w - pad * 2).max(120);
    // 根据多行正文实际换行高度动态计算卡片高度，避免报错文案被截断。
    let mut body_h = (48.0 * s).round() as i32;
    if !state.body.is_empty() {
        let mut line_h = (22.0 * s).round() as i32;
        let max_chars = ((inner_w as f32) / (13.0 * s * 0.92)).max(12.0) as usize;
        let mut lines = 0i32;
        for paragraph in state.body.split('\n') {
            let mut width_units = 0usize;
            for ch in paragraph.chars() {
                width_units += if ch.is_ascii() { 1 } else { 2 };
            }
            let est = ((width_units + max_chars * 2 - 1) / (max_chars * 2).max(1)).max(1) as i32;
            lines += est;
        }
        line_h = line_h.max((21.0 * s).round() as i32);
        body_h = (lines * line_h).max((40.0 * s).round() as i32);
    }
    let header_h = pad + (40.0 * s).round() as i32;
    let footer_h = (64.0 * s).round() as i32;
    let base_card_h = (header_h + body_h + footer_h).clamp((196.0 * s).round() as i32, (h - 24).max(196));
    let card_scale = 0.94 + 0.06 * eased;
    let scaled_w = (card_w as f32 * card_scale).round() as i32;
    let scaled_h = (base_card_h as f32 * card_scale).round() as i32;
    let dy = ((1.0 - eased) * 8.0 * s).round() as i32;
    let card_x = ((w - scaled_w) / 2).max(12);
    let card_y = (((h - scaled_h) / 2) + dy).max(12);
    let card_h = scaled_h;
    let radius = 12.0 * s;
    canvas.surface.fill_round_rect(card_x as f32, card_y as f32, scaled_w as f32, card_h as f32, radius, ui::CARD, eased);
    canvas.surface.stroke_round_rect(card_x as f32, card_y as f32, scaled_w as f32, card_h as f32, radius, 1.0, ui::BORDER_STRONG, eased);

    let button_h = (36.0 * s).round() as i32;
    let button_y = card_y + card_h - (52.0 * s).round() as i32;
    let gap = (12.0 * s).round() as i32;
    let widths: Vec<i32> = state
        .actions
        .iter()
        .map(|action| {
            let base = if action.label.chars().count() > 4 { 104.0 } else { 88.0 };
            (base * s).round() as i32
        })
        .collect();
    let total_w: i32 = widths.iter().sum::<i32>() + gap * (state.actions.len() as i32 - 1).max(0);
    let mut bx = card_x + scaled_w - pad - total_w;
    let mut rects = Vec::with_capacity(state.actions.len());
    for (idx, (action, bw)) in state.actions.iter().zip(widths.iter().copied()).enumerate() {
        let hovered = state.hover == Some(idx);
        let rect = RECT { left: bx, top: button_y, right: bx + bw, bottom: button_y + button_h };
        rects.push(rect);
        let r = 8.0 * s;
        match action.role {
            ModalRole::Primary => {
                canvas.surface.fill_round_rect(
                    rect.left as f32,
                    rect.top as f32,
                    (rect.right - rect.left) as f32,
                    (rect.bottom - rect.top) as f32,
                    r,
                    if hovered { ui::PRIMARY_HOVER } else { ui::PRIMARY_BG },
                    eased,
                );
            }
            ModalRole::Secondary => {
                canvas.surface.fill_round_rect(
                    rect.left as f32,
                    rect.top as f32,
                    (rect.right - rect.left) as f32,
                    (rect.bottom - rect.top) as f32,
                    r,
                    if hovered { ui::HOVER } else { ui::CARD },
                    eased,
                );
                canvas.surface.stroke_round_rect(
                    rect.left as f32 + 0.5,
                    rect.top as f32 + 0.5,
                    (rect.right - rect.left) as f32 - 1.0,
                    (rect.bottom - rect.top) as f32 - 1.0,
                    r,
                    1.0,
                    ui::BORDER_STRONG,
                    eased,
                );
            }
        }
        bx += bw + gap;
    }

    canvas.flush_pixels();

    if eased > 0.15 {
        let title_rect = RECT {
            left: card_x + pad,
            top: card_y + pad,
            right: card_x + scaled_w - pad,
            bottom: card_y + pad + (32.0 * s).round() as i32,
        };
        canvas.draw_text(
            state.fonts.title,
            &state.title,
            title_rect,
            ui::INK,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        let body_top = card_y + header_h;
        let body_bottom = (button_y - (16.0 * s).round() as i32).max(body_top + (20.0 * s).round() as i32);
        canvas.draw_text(
            state.fonts.body,
            &state.body,
            RECT { left: card_x + pad, top: body_top, right: card_x + scaled_w - pad, bottom: body_bottom },
            ui::INK_MUTED,
            DT_LEFT | DT_TOP | DT_WORDBREAK | DT_NOPREFIX,
        );
        for (action, rect) in state.actions.iter().zip(rects.iter()) {
            let color = match action.role {
                ModalRole::Primary => ui::PRIMARY_TEXT,
                ModalRole::Secondary => ui::INK,
            };
            canvas.draw_text(
                state.fonts.button,
                &action.label,
                RECT { left: rect.left + (6.0 * s) as i32, top: rect.top, right: rect.right - (6.0 * s) as i32, bottom: rect.bottom },
                color,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
    }
    state.rects = rects;
    canvas.blit_to(hdc, 0, 0);
    drop(guard);
    let _ = EndPaint(hwnd, &mut ps);
    LRESULT(0)
}