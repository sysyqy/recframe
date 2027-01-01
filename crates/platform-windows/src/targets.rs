//! 录制目标：枚举显示器与窗口，解析保存的目标，以及“每次询问”的选择窗口和区域框选。

use std::ffi::c_void;
use std::sync::Mutex;

use recframe_core::error::{Error, Result};
use recframe_core::log;
use recframe_core::settings::SavedTarget;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateCompatibleDC, CreateDIBSection, CreateSolidBrush, DeleteDC, DeleteObject, EndPaint,
    EnumDisplayMonitors, EnumDisplaySettingsW, GetDC, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, ReleaseDC,
    SelectObject, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, AC_SRC_OVER,
    DEVMODEW, DIB_RGB_COLORS, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER,
    ENUM_CURRENT_SETTINGS, HALFTONE, HBRUSH, HDC, HFONT, HGDIOBJ, HMONITOR, MONITORINFO, MONITORINFOEXW,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED, ODT_LISTBOX};
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetKeyState, IsWindowEnabled, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE,
    TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos,
    GetDlgItem, GetMessageW, GetSystemMetrics, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, HWND_TOPMOST, IsDialogMessageW, IsHungAppWindow, IsIconic, IsWindowVisible, LoadCursorW, PostMessageW,
    RegisterClassExW, SendMessageW, SetCursor, SetForegroundWindow, SetWindowPos, ShowWindow, TranslateMessage,
    UpdateLayeredWindow, BS_OWNERDRAW, DC_HASDEFID, DM_GETDEFID, DM_SETDEFID, GWL_EXSTYLE, HICON, HMENU, IDC_ARROW,
    IDC_CROSS, IDC_HAND, LB_ADDSTRING, LB_GETCURSEL, LB_SETCURSEL, LBN_DBLCLK, LBS_HASSTRINGS, LBS_NOINTEGRALHEIGHT,
    LBS_NOTIFY, LBS_OWNERDRAWFIXED, MONITORINFOF_PRIMARY, MSG, SM_CXICON, SM_CXSMICON, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, ULW_ALPHA,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLOSE, WM_COMMAND, WM_CTLCOLORLISTBOX, WM_DESTROY, WM_DRAWITEM,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MEASUREITEM, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONUP, WM_SETCURSOR, WM_SETFONT, WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
    WS_VSCROLL,
};

use crate::ui::{self, ButtonStyle, DibCanvas, GlyphKind};
use crate::win::wide;

const PICKER_CLASS: &str = "RECFrameTargetPicker";
const REGION_CLASS: &str = "RECFrameRegionPicker";
const WM_MOUSELEAVE: u32 = 0x02A3;
const ID_LIST: i32 = 101;
const ID_REGION: i32 = 201;

#[derive(Clone)]
pub struct MonitorInfo {
    pub index: usize,
    pub hmon: HMONITOR,
    pub rect: RECT,
    pub primary: bool,
    pub device: String,
    pub refresh_hz: u32,
}

impl MonitorInfo {
    pub fn describe(&self) -> String {
        let w = self.rect.right - self.rect.left;
        let h = self.rect.bottom - self.rect.top;
        format!(
            "显示器 {}{}（{}×{}，{} Hz）",
            self.index + 1,
            if self.primary { "（主显示器）" } else { "" },
            w,
            h,
            self.refresh_hz
        )
    }

    fn split_label(&self) -> (String, String) {
        let w = self.rect.right - self.rect.left;
        let h = self.rect.bottom - self.rect.top;
        let primary = if self.primary { " · 主显示器" } else { "" };
        (
            format!("显示器 {}{}", self.index + 1, primary),
            format!("{w} × {h} · {} Hz", self.refresh_hz),
        )
    }
}

#[derive(Clone)]
pub struct WindowInfo {
    pub hwnd: HWND,
    pub title: String,
    pub rect: RECT,
    pub refresh_hz: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    Monitor,
    Window,
    Region,
}

/// 用户选中的目标，或者从设置里读出来的目标。
#[derive(Clone)]
pub enum TargetChoice {
    Monitor(usize),
    Window { hwnd: HWND, title: String },
    Region { rect: RECT },
}

unsafe impl Send for TargetChoice {}

impl TargetChoice {
    pub fn describe(&self) -> String {
        match self {
            Self::Monitor(index) => format!("显示器 {}", index + 1),
            Self::Window { title, .. } => format!("窗口：{title}"),
            Self::Region { rect } => format!("区域 {}×{}", rect.right - rect.left, rect.bottom - rect.top),
        }
    }
}

/// 解析好的录制目标。
#[derive(Clone)]
pub struct ResolvedTarget {
    pub kind: TargetKind,
    pub hmon: Option<HMONITOR>,
    pub hwnd: Option<HWND>,
    pub source_rect: RECT,
    pub rect: RECT,
    pub monitor_index: usize,
    pub refresh_hz: u32,
    pub saved: Option<SavedTarget>,
    pub title: String,
}

impl ResolvedTarget {
    pub fn width(&self) -> u32 {
        (self.rect.right - self.rect.left).max(2) as u32
    }

    pub fn height(&self) -> u32 {
        (self.rect.bottom - self.rect.top).max(2) as u32
    }
}

pub fn virtual_screen() -> RECT {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        RECT { left: x, top: y, right: x + w, bottom: y + h }
    }
}

pub fn monitors() -> Vec<MonitorInfo> {
    let mut raw: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_monitor_proc),
            LPARAM(&mut raw as *mut Vec<HMONITOR> as isize),
        );
    }
    let mut list: Vec<(String, MonitorInfo)> = Vec::new();
    for hmon in raw {
        unsafe {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(hmon, &mut info.monitorInfo as *mut MONITORINFO).as_bool() {
                let end = info.szDevice.iter().position(|unit| *unit == 0).unwrap_or(info.szDevice.len());
                let device = String::from_utf16_lossy(&info.szDevice[..end]);
                let primary = info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
                let refresh_hz = refresh_hz(&device);
                list.push((
                    device.clone(),
                    MonitorInfo {
                        index: 0,
                        hmon,
                        rect: info.monitorInfo.rcMonitor,
                        primary,
                        device,
                        refresh_hz,
                    },
                ));
            }
        }
    }
    list.sort_by(|a, b| display_number(&a.0).cmp(&display_number(&b.0)).then(a.0.cmp(&b.0)));
    list.into_iter()
        .enumerate()
        .map(|(index, (_, mut info))| {
            info.index = index;
            info
        })
        .collect()
}

fn display_number(device: &str) -> u32 {
    device
        .rsplit(|c: char| !c.is_ascii_digit())
        .next()
        .and_then(|digits| digits.parse().ok())
        .unwrap_or(u32::MAX)
}

unsafe extern "system" fn enum_monitor_proc(hmon: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> windows::core::BOOL {
    let list = &mut *(data.0 as *mut Vec<HMONITOR>);
    list.push(hmon);
    windows::core::BOOL(1)
}

fn refresh_hz(device: &str) -> u32 {
    unsafe {
        let name = wide(device);
        let mut mode = DEVMODEW::default();
        mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsW(PCWSTR(name.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode).as_bool() {
            let hz = mode.dmDisplayFrequency;
            if (24..=360).contains(&hz) {
                return hz;
            }
        }
    }
    60
}

pub fn mouse_monitor() -> Result<MonitorInfo> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }.map_err(|err| Error::message("读取鼠标位置", err.message()))?;
    monitor_from_point(point.x, point.y)
}

pub fn monitor_from_point(x: i32, y: i32) -> Result<MonitorInfo> {
    let hmon = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
    let all = monitors();
    if let Some(found) = all.iter().find(|item| item.hmon == hmon) {
        return Ok(found.clone());
    }
    all.into_iter()
        .next()
        .ok_or_else(|| Error::message("查找显示器", "没有找到任何显示器"))
}

pub fn monitor_by_index(index: usize) -> Result<MonitorInfo> {
    let all = monitors();
    if let Some(found) = all.get(index) {
        return Ok(found.clone());
    }
    all.into_iter()
        .next()
        .ok_or_else(|| Error::message("查找显示器", "没有找到任何显示器"))
}

/// 当前桌面上可以录制的窗口：可见、有标题、没有最小化、不是本程序自己的窗口。
pub fn windows() -> Vec<WindowInfo> {
    let mut hwnds: Vec<HWND> = Vec::new();
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::EnumWindows(
            Some(enum_window_proc),
            LPARAM(&mut hwnds as *mut Vec<HWND> as isize),
        );
    }
    let all = monitors();
    let mut out = Vec::new();
    for hwnd in hwnds {
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                continue;
            }
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            if ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 {
                continue;
            }
            let length = GetWindowTextLengthW(hwnd);
            if length <= 0 {
                continue;
            }
            let mut buffer = vec![0u16; length as usize + 1];
            let copied = GetWindowTextW(hwnd, &mut buffer) as usize;
            let title = String::from_utf16_lossy(&buffer[..copied]);
            let title = title.trim();
            if title.is_empty() {
                continue;
            }
            if is_ignored_class(hwnd) {
                continue;
            }
            let mut cloaked = 0u32;
            if DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                &mut cloaked as *mut u32 as *mut core::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            )
            .is_ok()
                && cloaked != 0
            {
                continue;
            }
            let Some(rect) = window_rect(hwnd) else {
                continue;
            };
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            if w < 80 || h < 60 {
                continue;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == std::process::id() {
                continue;
            }
            let hz = all
                .iter()
                .find(|m| {
                    let cx = (rect.left + rect.right) / 2;
                    let cy = (rect.top + rect.bottom) / 2;
                    cx >= m.rect.left && cx < m.rect.right && cy >= m.rect.top && cy < m.rect.bottom
                })
                .map(|m| m.refresh_hz)
                .unwrap_or(60);
            out.push(WindowInfo { hwnd, title: title.to_string(), rect, refresh_hz: hz });
        }
    }
    out.truncate(80);
    out
}

unsafe extern "system" fn enum_window_proc(hwnd: HWND, data: LPARAM) -> windows::core::BOOL {
    let list = &mut *(data.0 as *mut Vec<HWND>);
    list.push(hwnd);
    windows::core::BOOL(1)
}

fn is_ignored_class(hwnd: HWND) -> bool {
    let mut buffer = [0u16; 64];
    let len = unsafe { windows::Win32::UI::WindowsAndMessaging::GetClassNameW(hwnd, &mut buffer) } as usize;
    let name = String::from_utf16_lossy(&buffer[..len]);
    matches!(
        name.as_str(),
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "ApplicationManager_DesktopShellWindow"
            | PICKER_CLASS
            | REGION_CLASS
            | "RECFrameTrayWindow"
            | "RECFrameSettings"
            | "RECFrameOverlay"
    )
}

pub fn window_rect(hwnd: HWND) -> Option<RECT> {
    unsafe {
        let mut rect = RECT::default();
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut core::ffi::c_void,
            std::mem::size_of::<RECT>() as u32,
        )
        .is_ok()
            && rect.right > rect.left
            && rect.bottom > rect.top
        {
            return Some(rect);
        }
        windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rect).ok()?;
        Some(rect)
    }
}

pub fn resolve(choice: &TargetChoice) -> Result<ResolvedTarget> {
    match choice {
        TargetChoice::Monitor(index) => {
            let info = monitor_by_index(*index)?;
            Ok(ResolvedTarget {
                kind: TargetKind::Monitor,
                hmon: Some(info.hmon),
                hwnd: None,
                source_rect: RECT {
                    left: 0,
                    top: 0,
                    right: info.rect.right - info.rect.left,
                    bottom: info.rect.bottom - info.rect.top,
                },
                rect: info.rect,
                monitor_index: info.index,
                refresh_hz: info.refresh_hz,
                saved: Some(SavedTarget::Monitor(info.index)),
                title: format!("显示器 {}", info.index + 1),
            })
        }
        TargetChoice::Window { hwnd, title } => {
            let rect = window_rect(*hwnd)
                .ok_or_else(|| Error::message("读取窗口位置", "窗口可能已经关闭"))?;
            if rect.right - rect.left < 2 || rect.bottom - rect.top < 2 {
                return Err(Error::message("读取窗口位置", "窗口太小或已最小化"));
            }
            let monitor = monitor_from_point((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2)?;
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            Ok(ResolvedTarget {
                kind: TargetKind::Window,
                hmon: Some(monitor.hmon),
                hwnd: Some(*hwnd),
                source_rect: RECT { left: 0, top: 0, right: width, bottom: height },
                rect,
                monitor_index: monitor.index,
                refresh_hz: monitor.refresh_hz,
                saved: None,
                title: title.clone(),
            })
        }
        TargetChoice::Region { rect } => {
            let vs = virtual_screen();
            let left = rect.left.max(vs.left);
            let top = rect.top.max(vs.top);
            let right = rect.right.min(vs.right);
            let bottom = rect.bottom.min(vs.bottom);
            if right - left < 16 || bottom - top < 16 {
                return Err(Error::message("解析录制区域", "区域太小或不在屏幕内"));
            }
            let clipped = RECT { left, top, right, bottom };
            let monitor = monitor_from_point((left + right) / 2, (top + bottom) / 2)?;
            let source = RECT {
                left: (clipped.left - monitor.rect.left).max(0),
                top: (clipped.top - monitor.rect.top).max(0),
                right: ((clipped.right - monitor.rect.left).min(monitor.rect.right - monitor.rect.left)).max(0),
                bottom: ((clipped.bottom - monitor.rect.top).min(monitor.rect.bottom - monitor.rect.top)).max(0),
            };
            Ok(ResolvedTarget {
                kind: TargetKind::Region,
                hmon: Some(monitor.hmon),
                hwnd: None,
                source_rect: source,
                rect: clipped,
                monitor_index: monitor.index,
                refresh_hz: monitor.refresh_hz,
                saved: Some(SavedTarget::Region {
                    x: clipped.left,
                    y: clipped.top,
                    width: (clipped.right - clipped.left) as u32,
                    height: (clipped.bottom - clipped.top) as u32,
                }),
                title: "区域".to_string(),
            })
        }
    }
}

pub fn choice_from_saved(saved: SavedTarget) -> TargetChoice {
    match saved {
        SavedTarget::Monitor(index) => TargetChoice::Monitor(index),
        SavedTarget::Region { x, y, width, height } => TargetChoice::Region {
            rect: RECT { left: x, top: y, right: x + width as i32, bottom: y + height as i32 },
        },
    }
}

// ---------------------------------------------------------------------------
// 每次询问：现代暖纸风格目标选择窗口
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub(crate) struct Thumb {
    pub(crate) w: i32,
    pub(crate) h: i32,
    pub(crate) pixels: Vec<u32>,
}

const THUMB_W: i32 = 192;
const THUMB_H: i32 = 108;

fn thumb_dib_info(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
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
    }
}

/// 从任意源 DC 的矩形区域缩放生成 160×90 的 BGRA 缩略图。
unsafe fn stretch_region_to_thumb(src: HDC, rect: RECT) -> Option<Thumb> {
    let sw = rect.right - rect.left;
    let sh = rect.bottom - rect.top;
    if sw < 8 || sh < 8 || src.0.is_null() {
        return None;
    }
    let screen = GetDC(None);
    let mem = CreateCompatibleDC(Some(screen));
    if mem.0.is_null() {
        ReleaseDC(None, screen);
        return None;
    }
    let info = thumb_dib_info(THUMB_W, THUMB_H);
    let mut bits: *mut c_void = std::ptr::null_mut();
    let result = match CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
        Ok(bitmap) if !bits.is_null() => {
            let old = SelectObject(mem, HGDIOBJ(bitmap.0));
            SetStretchBltMode(mem, HALFTONE);
            let ok = StretchBlt(mem, 0, 0, THUMB_W, THUMB_H, Some(src), rect.left, rect.top, sw, sh, SRCCOPY)
                .as_bool();
            let thumb = if ok {
                let len = (THUMB_W as usize) * (THUMB_H as usize);
                let slice = std::slice::from_raw_parts(bits as *const u32, len);
                Some(Thumb { w: THUMB_W, h: THUMB_H, pixels: slice.to_vec() })
            } else {
                None
            };
            SelectObject(mem, old);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            thumb
        }
        _ => None,
    };
    let _ = DeleteDC(mem);
    ReleaseDC(None, screen);
    result
}

unsafe fn capture_monitor_thumb(rect: &RECT) -> Option<Thumb> {
    let screen = GetDC(None);
    if screen.0.is_null() {
        return None;
    }
    let out = stretch_region_to_thumb(screen, *rect);
    ReleaseDC(None, screen);
    out
}

unsafe fn capture_window_thumb(hwnd: HWND, rect: &RECT) -> Option<Thumb> {
    let sw = rect.right - rect.left;
    let sh = rect.bottom - rect.top;
    if sw < 16 || sh < 16 || IsHungAppWindow(hwnd).as_bool() {
        return None;
    }
    let screen = GetDC(None);
    if screen.0.is_null() {
        return None;
    }
    let mut out = None;
    // 常见窗口尺寸用 PrintWindow 离屏渲染，避免被选择窗口自身遮挡；过大的窗口退回屏幕抓取。
    if sw <= 1600 && sh <= 1200 {
        let mem = CreateCompatibleDC(Some(screen));
        if !mem.0.is_null() {
            let info = thumb_dib_info(sw, sh);
            let mut bits: *mut c_void = std::ptr::null_mut();
            if let Ok(bitmap) = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                let old = SelectObject(mem, HGDIOBJ(bitmap.0));
                if PrintWindow(hwnd, mem, PRINT_WINDOW_FLAGS(2)).as_bool() {
                    out = stretch_region_to_thumb(mem, RECT { left: 0, top: 0, right: sw, bottom: sh });
                }
                SelectObject(mem, old);
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
            }
            let _ = DeleteDC(mem);
        }
    }
    if out.is_none() {
        out = stretch_region_to_thumb(screen, *rect);
    }
    ReleaseDC(None, screen);
    out
}

/// 设置页“上次目标”的缩略预览：按上次保存的显示器/区域截当前屏幕。
#[allow(dead_code)]
pub(crate) fn capture_saved_thumb(saved: SavedTarget) -> Option<Thumb> {
    unsafe {
        match saved {
            SavedTarget::Monitor(index) => {
                let monitor = monitors().into_iter().find(|m| m.index == index)?;
                capture_monitor_thumb(&monitor.rect)
            }
            SavedTarget::Region { x, y, width, height } => {
                let rect = RECT {
                    left: x,
                    top: y,
                    right: x.saturating_add(width as i32),
                    bottom: y.saturating_add(height as i32),
                };
                capture_monitor_thumb(&rect)
            }
        }
    }
}

/// 设置页「鼠标所在显示器」的缩略预览：抓光标当前所在显示器的当前屏幕内容。
#[allow(dead_code)]
pub(crate) fn capture_cursor_monitor_thumb() -> Option<Thumb> {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_err() {
            return None;
        }
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            capture_monitor_thumb(&info.rcMonitor)
        } else {
            None
        }
    }
}

#[derive(Clone)]
struct PickerRow {
    choice: TargetChoice,
    glyph: GlyphKind,
    title: String,
    subtitle: String,
    thumb: Option<Thumb>,
}

struct PickerState {
    rows: Vec<PickerRow>,
    result: Option<TargetChoice>,
    done: bool,
    scale: f32,
    font_title: HFONT,
    font_sub: HFONT,
    font_row: HFONT,
    font_row_sub: HFONT,
    font_btn: HFONT,
    card_brush: HBRUSH,
    icon_small: HICON,
    icon_big: HICON,
    hovered: Option<HWND>,
}

unsafe impl Send for PickerState {}

static PICKER: Mutex<Option<PickerState>> = Mutex::new(None);

/// 弹出目标选择窗口，返回用户选中的目标；取消时返回 None。
pub fn ask(owner: HWND, last: Option<&TargetChoice>) -> Option<TargetChoice> {
    let monitors = monitors();
    let windows = windows();
    let mut rows = Vec::new();
    for monitor in &monitors {
        let (title, subtitle) = monitor.split_label();
        rows.push(PickerRow {
            choice: TargetChoice::Monitor(monitor.index),
            glyph: GlyphKind::Monitor,
            title,
            subtitle,
            thumb: unsafe { capture_monitor_thumb(&monitor.rect) },
        });
    }
    for (index, window) in windows.iter().enumerate() {
        let w = window.rect.right - window.rect.left;
        let h = window.rect.bottom - window.rect.top;
        let thumb = if index < 12 {
            unsafe { capture_window_thumb(window.hwnd, &window.rect) }
        } else {
            None
        };
        rows.push(PickerRow {
            choice: TargetChoice::Window { hwnd: window.hwnd, title: window.title.clone() },
            glyph: GlyphKind::Window,
            title: truncate(&window.title, 48),
            subtitle: format!("窗口 · {w} × {h}"),
            thumb,
        });
    }

    unsafe {
        let module = match GetModuleHandleW(None) {
            Ok(module) => module,
            Err(_) => return None,
        };
        let class = wide(PICKER_CLASS);
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: windows::Win32::UI::WindowsAndMessaging::CS_HREDRAW
                | windows::Win32::UI::WindowsAndMessaging::CS_VREDRAW,
            lpfnWndProc: Some(picker_proc),
            hInstance: HINSTANCE(module.0),
            hCursor: cursor,
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let title = wide("RECFrame · 选择录制目标");
        let work = ui::monitor_work_rect_under_cursor();
        let picker = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            style,
            work.left + 80,
            work.top + 80,
            560,
            480,
            Some(owner),
            None,
            Some(HINSTANCE(module.0)),
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(_) => return None,
        };

        let dpi = ui::dpi_for_window(picker);
        let scale = dpi as f32 / 96.0;
        let s = |v: i32| -> i32 { (v as f32 * scale).round() as i32 };
        let client_w = s(544);
        let client_h = s(464);
        let mut frame = RECT { left: 0, top: 0, right: client_w, bottom: client_h };
        let _ = AdjustWindowRectExForDpi(&mut frame, style, false, WINDOW_EX_STYLE(0), dpi as u32);
        let win_w = frame.right - frame.left;
        let win_h = frame.bottom - frame.top;
        let x = work.left + ((work.right - work.left - win_w) / 2).max(0);
        let y = work.top + ((work.bottom - work.top - win_h) / 2).max(0);
        let _ = SetWindowPos(picker, None, x, y, win_w, win_h, SWP_NOZORDER);

        ui::apply_window_chrome(picker);
        let icon_small = ui::create_brand_icon(GetSystemMetrics(SM_CXSMICON).max(16), ui::REC_BRAND, false);
        let icon_big = ui::create_brand_icon(GetSystemMetrics(SM_CXICON).max(32), ui::REC_BRAND, false);
        ui::set_window_icons(picker, icon_small, icon_big);

        let font_title = ui::make_font(dpi, 18.0, 700, false);
        let font_sub = ui::make_font(dpi, 12.5, 400, false);
        let font_row = ui::make_font(dpi, 13.5, 600, false);
        let font_row_sub = ui::make_font(dpi, 11.5, 400, false);
        let font_btn = ui::make_font(dpi, 13.0, 600, false);
        let card_brush = CreateSolidBrush(ui::colorref(ui::CARD));

        if let Ok(mut guard) = PICKER.lock() {
            *guard = Some(PickerState {
                rows: rows.clone(),
                result: None,
                done: false,
                scale,
                font_title,
                font_sub,
                font_row,
                font_row_sub,
                font_btn,
                card_brush,
                icon_small,
                icon_big,
                hovered: None,
            });
        }

        let list_class = wide("LISTBOX");
        let list_style = WS_CHILD
            | WS_VISIBLE
            | WS_VSCROLL
            | WS_TABSTOP
            | WINDOW_STYLE((LBS_NOTIFY | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT) as u32);
        let list = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(list_class.as_ptr()),
            PCWSTR::null(),
            list_style,
            s(25),
            s(81),
            client_w - s(50),
            s(312),
            Some(picker),
            Some(HMENU(ID_LIST as *mut c_void)),
            Some(HINSTANCE(module.0)),
            None,
        )
        .unwrap_or_default();
        SendMessageW(list, WM_SETFONT, Some(WPARAM(font_row.0 as usize)), Some(LPARAM(0)));
        for row in &rows {
            let wide_text = wide(&row.title);
            SendMessageW(list, LB_ADDSTRING, Some(WPARAM(0)), Some(LPARAM(wide_text.as_ptr() as isize)));
        }

        let mut initial = 0usize;
        if let Some(last) = last {
            for (index, row) in rows.iter().enumerate() {
                let same = match (last, &row.choice) {
                    (TargetChoice::Monitor(a), TargetChoice::Monitor(b)) => a == b,
                    (TargetChoice::Region { rect: a }, TargetChoice::Region { rect: b }) => a == b,
                    (TargetChoice::Window { hwnd: a, .. }, TargetChoice::Window { hwnd: b, .. }) => a == b,
                    _ => false,
                };
                if same {
                    initial = index;
                    break;
                }
            }
        }
        SendMessageW(list, LB_SETCURSEL, Some(WPARAM(initial)), Some(LPARAM(0)));

        let btn_class = wide("BUTTON");
        let owner_btn = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32);
        let make_btn = |text: &str, bx: i32, bw: i32, id: i32| {
            let wt = wide(text);
            let h = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_class.as_ptr()),
                PCWSTR(wt.as_ptr()),
                owner_btn,
                s(bx),
                s(412),
                s(bw),
                s(34),
                Some(picker),
                Some(HMENU(id as usize as *mut c_void)),
                Some(HINSTANCE(module.0)),
                None,
            )
            .unwrap_or_default();
            SendMessageW(h, WM_SETFONT, Some(WPARAM(font_btn.0 as usize)), Some(LPARAM(0)));
        };
        make_btn("框选区域…", 24, 112, ID_REGION);
        make_btn("取消", 544 - 24 - 96 - 10 - 92, 92, 2);
        make_btn("开始录制", 544 - 24 - 96, 96, 1);
        let _ = SendMessageW(picker, DM_SETDEFID, Some(WPARAM(1)), Some(LPARAM(0)));

        let _ = ShowWindow(picker, SW_SHOW);
        let _ = SetForegroundWindow(picker);
        let _ = SetFocus(Some(list));

        let mut message = MSG::default();
        loop {
            let code = GetMessageW(&mut message, None, 0, 0);
            if code.0 <= 0 {
                break;
            }
            if IsDialogMessageW(picker, &message).as_bool() {
                // 回车、Esc、Tab 由对话框处理。
            } else {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            let done = PICKER.lock().ok().and_then(|guard| guard.as_ref().map(|state| state.done)).unwrap_or(true);
            if done {
                break;
            }
        }

        let result = PICKER.lock().ok().and_then(|mut guard| guard.take()).and_then(|state| {
            for font in [
                state.font_title,
                state.font_sub,
                state.font_row,
                state.font_row_sub,
                state.font_btn,
            ] {
                if !font.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(font.0));
                }
            }
            if !state.card_brush.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(state.card_brush.0));
            }
            for icon in [state.icon_small, state.icon_big] {
                if !icon.0.is_null() {
                    let _ = DestroyIcon(icon);
                }
            }
            state.result
        });
        if !picker.0.is_null() {
            let _ = DestroyWindow(picker);
        }
        log::info(format!("目标选择：{}", result.as_ref().map(|r| r.describe()).unwrap_or_else(|| "已取消".to_string())));
        result
    }
}

fn paint_picker_surface(canvas: &mut DibCanvas, font_title: HFONT, font_sub: HFONT, scale: f32) {
    let w = canvas.surface.width;
    let h = canvas.surface.height;
    let s = scale.max(1.0);
    let si = |v: i32| -> i32 { (v as f32 * s).round() as i32 };

    canvas.surface.fill(ui::CANVAS);
    // 列表卡片外框
    let card_x = 24.0 * s;
    let card_y = 80.0 * s;
    let card_w = (w as f32 - 48.0 * s).max(1.0);
    let card_h = 314.0 * s;
    canvas.surface.fill_round_rect(card_x, card_y, card_w, card_h, 12.0 * s, ui::CARD, 1.0);
    canvas.surface.stroke_round_rect(card_x, card_y, card_w, card_h, 12.0 * s, 1.0 * s, ui::BORDER, 1.0);

    // 底部细分割线
    canvas.surface.fill_rect(0.0, (h - si(64)) as f32, w as f32, 1.0, ui::DIVIDER, 1.0);

    canvas.flush_pixels();
    canvas.draw_text(
        font_title,
        "选择录制目标",
        RECT { left: si(24), top: si(18), right: w - si(24), bottom: si(46) },
        ui::INK,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    canvas.draw_text(
        font_sub,
        "双击开始录制，或点左下角框选区域",
        RECT { left: si(24), top: si(46), right: w - si(24), bottom: si(68) },
        ui::INK_SUB,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
}

fn draw_picker_row(
    hdc: HDC,
    rect: RECT,
    row: &PickerRow,
    selected: bool,
    focused: bool,
    font_row: HFONT,
    font_row_sub: HFONT,
    scale: f32,
) {
    let w = (rect.right - rect.left).max(1);
    let h = (rect.bottom - rect.top).max(1);
    let Some(mut canvas) = DibCanvas::new(w, h) else { return };
    let s = scale.max(1.0);

    canvas.surface.fill(ui::CARD);
    if selected {
        canvas.surface.fill_round_rect(
            6.0 * s,
            4.0 * s,
            (w as f32 - 12.0 * s).max(1.0),
            (h as f32 - 8.0 * s).max(1.0),
            8.0 * s,
            ui::SELECTED_BG,
            1.0,
        );
        canvas.surface.fill_round_rect(
            10.0 * s,
            12.0 * s,
            3.0 * s,
            (h as f32 - 24.0 * s).max(2.0),
            1.5 * s,
            ui::ACCENT,
            1.0,
        );
        if focused {
            canvas.surface.stroke_round_rect(
                6.0 * s,
                4.0 * s,
                (w as f32 - 12.0 * s).max(1.0),
                (h as f32 - 8.0 * s).max(1.0),
                8.0 * s,
                1.0 * s,
                ui::ACCENT,
                0.7,
            );
        }
    } else {
        canvas.surface.fill_rect(14.0 * s, h as f32 - 1.0, (w as f32 - 28.0 * s).max(0.0), 1.0, ui::DIVIDER, 1.0);
    }

    let badge_x = 18.0 * s;
    let badge_sz = 32.0 * s;
    let badge_y = (h as f32 - badge_sz) * 0.5;
    let badge_bg = if selected { ui::INPUT } else { ui::CARD_ALT };
    canvas.surface.fill_round_rect(badge_x, badge_y, badge_sz, badge_sz, 8.0 * s, badge_bg, 1.0);
    canvas.surface.stroke_round_rect(badge_x, badge_y, badge_sz, badge_sz, 8.0 * s, 1.0, ui::BORDER, 1.0);
    ui::draw_glyph(
        &mut canvas.surface,
        row.glyph,
        badge_x + badge_sz * 0.5,
        badge_y + badge_sz * 0.5,
        16.0 * s,
        if selected { ui::ACCENT } else { ui::INK_MUTED },
        s,
    );

    // 右侧目标缩略预览（16:9），没有可用缩略图时保留同样的占位框，保证文字基线一致。
    let tw = (80.0 * s).round() as i32;
    let th = (45.0 * s).round() as i32;
    let tx_pv = w - (12.0 * s).round() as i32 - tw;
    let ty_pv = ((h - th) as f32 * 0.5).round() as i32;
    let inset = (2.0 * s).round().max(1.0) as i32;
    canvas.surface.fill_round_rect(
        tx_pv as f32,
        ty_pv as f32,
        tw as f32,
        th as f32,
        6.0 * s,
        if selected { ui::INPUT } else { ui::CARD_ALT },
        1.0,
    );
    canvas.surface.stroke_round_rect(
        tx_pv as f32,
        ty_pv as f32,
        tw as f32,
        th as f32,
        6.0 * s,
        1.0 * s,
        ui::BORDER,
        1.0,
    );

    canvas.flush_pixels();
    if let Some(thumb) = row.thumb.as_ref() {
        canvas.draw_bitmap(
            tx_pv + inset,
            ty_pv + inset,
            tw - inset * 2,
            th - inset * 2,
            &thumb.pixels,
            thumb.w,
            thumb.h,
        );
    }
    let tx = (62.0 * s).round() as i32;
    let tr = tx_pv - (10.0 * s).round() as i32;
    canvas.draw_text(
        font_row,
        &row.title,
        RECT { left: tx, top: (8.0 * s).round() as i32, right: tr, bottom: (30.0 * s).round() as i32 },
        if selected { ui::ACCENT_DEEP } else { ui::INK },
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
    canvas.draw_text(
        font_row_sub,
        &row.subtitle,
        RECT { left: tx, top: (30.0 * s).round() as i32, right: tr, bottom: h - (5.0 * s).round() as i32 },
        ui::INK_SUB,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
    if row.thumb.is_none() {
        canvas.draw_text(
            font_row_sub,
            "无预览",
            RECT { left: tx_pv, top: ty_pv, right: tx_pv + tw, bottom: ty_pv + th },
            ui::INK_SUB,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }

    canvas.blit_to(hdc, rect.left, rect.top);
}

unsafe extern "system" fn picker_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        DM_GETDEFID => return LRESULT(((DC_HASDEFID << 16) | 1) as isize),
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let snapshot = PICKER
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|st| (st.font_title, st.font_sub, st.scale)));
            if let (Some((font_title, font_sub, scale)), Some(mut canvas)) =
                (snapshot, DibCanvas::new(rc.right - rc.left, rc.bottom - rc.top))
            {
                paint_picker_surface(&mut canvas, font_title, font_sub, scale);
                canvas.blit_to(hdc, 0, 0);
            }
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_CTLCOLORLISTBOX => {
            if let Ok(guard) = PICKER.lock() {
                if let Some(st) = guard.as_ref() {
                    return LRESULT(st.card_brush.0 as isize);
                }
            }
        }
        WM_MEASUREITEM => {
            let mis = &mut *(lparam.0 as *mut MEASUREITEMSTRUCT);
            if mis.CtlID == ID_LIST as u32 {
                let scale = PICKER.lock().ok().and_then(|g| g.as_ref().map(|s| s.scale)).unwrap_or(1.0);
                mis.itemHeight = (60.0 * scale).round() as u32;
                return LRESULT(1);
            }
        }
        WM_DRAWITEM => {
            let dis = &*(lparam.0 as *const DRAWITEMSTRUCT);
            if dis.CtlType == ODT_LISTBOX && dis.CtlID == ID_LIST as u32 {
                if let Ok(guard) = PICKER.lock() {
                    if let Some(st) = guard.as_ref() {
                        if let Some(row) = st.rows.get(dis.itemID as usize) {
                            draw_picker_row(
                                dis.hDC,
                                dis.rcItem,
                                row,
                                (dis.itemState.0 & ODS_SELECTED.0) != 0,
                                (dis.itemState.0 & ODS_FOCUS.0) != 0,
                                st.font_row,
                                st.font_row_sub,
                                st.scale,
                            );
                            return LRESULT(1);
                        }
                    }
                }
                return LRESULT(1);
            }
            let id = dis.CtlID as i32;
            if matches!(id, 1 | 2 | ID_REGION) {
                if let Ok(guard) = PICKER.lock() {
                    if let Some(st) = guard.as_ref() {
                        let text = match id {
                            1 => "开始录制",
                            2 => "取消",
                            _ => "框选区域…",
                        };
                        let style = if id == 1 { ButtonStyle::Primary } else { ButtonStyle::Secondary };
                        let hovered = st.hovered == Some(dis.hwndItem);
                        ui::draw_button(
                            dis.hDC,
                            dis.rcItem,
                            text,
                            st.font_btn,
                            style,
                            hovered,
                            (dis.itemState.0 & ODS_SELECTED.0) != 0,
                            (dis.itemState.0 & ODS_DISABLED.0) != 0,
                            (dis.itemState.0 & ODS_FOCUS.0) != 0,
                            ui::CANVAS,
                            st.scale,
                        );
                        return LRESULT(1);
                    }
                }
            }
        }
        WM_SETCURSOR => {
            let target = HWND(wparam.0 as *mut c_void);
            let is_btn = GetDlgItem(Some(hwnd), 1).ok() == Some(target)
                || GetDlgItem(Some(hwnd), 2).ok() == Some(target)
                || GetDlgItem(Some(hwnd), ID_REGION).ok() == Some(target);
            let new_hover = if is_btn && IsWindowEnabled(target).as_bool() {
                Some(target)
            } else {
                None
            };
            let prev = if let Ok(mut guard) = PICKER.lock() {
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
            let old = PICKER.lock().ok().and_then(|mut g| g.as_mut().and_then(|st| st.hovered.take()));
            if let Some(h) = old {
                let _ = InvalidateRect(Some(h), None, false);
            }
            return LRESULT(0);
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if id == ID_LIST && code == LBN_DBLCLK {
                confirm_picker(hwnd);
                return LRESULT(0);
            }
            if id == ID_REGION {
                let owner = hwnd;
                let _ = ShowWindow(hwnd, SW_HIDE);
                let rect = pick_region(owner);
                if let Ok(mut guard) = PICKER.lock() {
                    if let Some(state) = guard.as_mut() {
                        if let Some(rect) = rect {
                            state.result = Some(TargetChoice::Region { rect });
                        }
                        state.done = true;
                    }
                }
                let _ = PostMessageW(Some(hwnd), WM_APP + 1, WPARAM(0), LPARAM(0));
                return LRESULT(0);
            }
            if id == 1 {
                confirm_picker(hwnd);
                return LRESULT(0);
            }
            if id == 2 {
                close_picker(hwnd, None);
                return LRESULT(0);
            }
        }
        message if message == WM_APP + 1 => {
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        WM_CLOSE => {
            close_picker(hwnd, None);
            return LRESULT(0);
        }
        WM_DESTROY => {
            if let Ok(mut guard) = PICKER.lock() {
                if let Some(state) = guard.as_mut() {
                    state.done = true;
                }
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, message, wparam, lparam)
}

fn confirm_picker(hwnd: HWND) {
    unsafe {
        let Ok(list) = GetDlgItem(Some(hwnd), ID_LIST) else {
            return;
        };
        let index = SendMessageW(list, LB_GETCURSEL, Some(WPARAM(0)), Some(LPARAM(0))).0;
        if index < 0 {
            return;
        }
        let choice = PICKER
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().and_then(|state| state.rows.get(index as usize).map(|r| r.choice.clone())));
        if choice.is_some() {
            close_picker(hwnd, choice);
        }
    }
}

fn close_picker(hwnd: HWND, result: Option<TargetChoice>) {
    if let Ok(mut guard) = PICKER.lock() {
        if let Some(state) = guard.as_mut() {
            state.result = result;
            state.done = true;
        }
    }
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

// ---------------------------------------------------------------------------
// 区域框选：全屏半透明遮罩，拖一个矩形（修复 WS_EX_LAYERED，带尺寸标签与提示胶囊）
// ---------------------------------------------------------------------------

struct RegionState {
    origin_x: i32,
    origin_y: i32,
    active_monitor: RECT,
    scale: f32,
    font_pill: HFONT,
    start: Option<(i32, i32)>,
    current: (i32, i32),
    result: Option<RECT>,
    done: bool,
    pixels: Vec<u32>,
}

unsafe impl Send for RegionState {}

static REGION: Mutex<Option<RegionState>> = Mutex::new(None);

/// 让用户拖一个矩形，返回桌面坐标（物理像素）；Esc、右键或太小都算取消。
pub fn pick_region(_owner: HWND) -> Option<RECT> {
    let vs = virtual_screen();
    let width = (vs.right - vs.left).max(1);
    let height = (vs.bottom - vs.top).max(1);
    let active_monitor = mouse_monitor().map(|m| m.rect).unwrap_or(vs);
    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() as i32 }.max(96);
    let scale = dpi as f32 / 96.0;
    let font_pill = ui::make_font(dpi, 12.5, 600, false);

    if let Ok(mut guard) = REGION.lock() {
        *guard = Some(RegionState {
            origin_x: vs.left,
            origin_y: vs.top,
            active_monitor,
            scale,
            font_pill,
            start: None,
            current: (vs.left, vs.top),
            result: None,
            done: false,
            pixels: vec![0; (width as usize) * (height as usize)],
        });
    }
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        let class = wide(REGION_CLASS);
        let cursor = LoadCursorW(None, IDC_CROSS).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(region_proc),
            hInstance: HINSTANCE(module.0),
            hCursor: cursor,
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            PCWSTR(class.as_ptr()),
            PCWSTR(class.as_ptr()),
            WS_POPUP,
            vs.left,
            vs.top,
            width,
            height,
            None,
            None,
            Some(HINSTANCE(module.0)),
            None,
        )
        .ok()?;
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), vs.left, vs.top, width, height, SWP_SHOWWINDOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetCapture(hwnd);
        render_region(hwnd, width, height);

        let mut message = MSG::default();
        loop {
            let code = GetMessageW(&mut message, None, 0, 0);
            if code.0 <= 0 {
                break;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
            let done = REGION.lock().ok().and_then(|guard| guard.as_ref().map(|state| state.done)).unwrap_or(true);
            if done {
                break;
            }
        }
        let result = REGION
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
            .and_then(|state| {
                if !state.font_pill.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(state.font_pill.0));
                }
                state.result
            });
        if GetCapture() == hwnd {
            let _ = ReleaseCapture();
        }
        let _ = DestroyWindow(hwnd);
        result
    }
}

fn clamp_to_vs(x: i32, y: i32) -> (i32, i32) {
    let vs = virtual_screen();
    (x.clamp(vs.left, vs.right), y.clamp(vs.top, vs.bottom))
}

fn region_rect(state: &RegionState) -> Option<RECT> {
    if let Some(start) = state.start {
        let x1 = start.0.min(state.current.0);
        let y1 = start.1.min(state.current.1);
        let x2 = start.0.max(state.current.0);
        let y2 = start.1.max(state.current.1);
        if x2 - x1 >= 16 && y2 - y1 >= 16 {
            return Some(RECT { left: x1, top: y1, right: x2, bottom: y2 });
        }
    }
    None
}

unsafe extern "system" fn region_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_LBUTTONDOWN => {
            let mut point = POINT::default();
            if GetCursorPos(&mut point).is_ok() {
                let (x, y) = clamp_to_vs(point.x, point.y);
                if let Ok(mut guard) = REGION.lock() {
                    if let Some(state) = guard.as_mut() {
                        state.start = Some((x, y));
                        state.current = (x, y);
                    }
                }
                let _ = SetCapture(hwnd);
                render_current(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let mut point = POINT::default();
            if GetCursorPos(&mut point).is_ok() {
                let (x, y) = clamp_to_vs(point.x, point.y);
                let changed = if let Ok(mut guard) = REGION.lock() {
                    if let Some(state) = guard.as_mut() {
                        if state.start.is_some() && state.current != (x, y) {
                            state.current = (x, y);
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
                if changed {
                    render_current(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if let Ok(mut guard) = REGION.lock() {
                if let Some(state) = guard.as_mut() {
                    let mut point = POINT::default();
                    if GetCursorPos(&mut point).is_ok() {
                        let (x, y) = clamp_to_vs(point.x, point.y);
                        if state.start.is_some() {
                            state.current = (x, y);
                        }
                    }
                    state.result = region_rect(state);
                    state.done = true;
                }
            }
            let _ = ReleaseCapture();
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if let Ok(mut guard) = REGION.lock() {
                if let Some(state) = guard.as_mut() {
                    state.result = None;
                    state.done = true;
                }
            }
            let _ = ReleaseCapture();
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == VK_ESCAPE.0 as usize || (GetKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0 {
                if let Ok(mut guard) = REGION.lock() {
                    if let Some(state) = guard.as_mut() {
                        state.result = None;
                        state.done = true;
                    }
                }
                let _ = ReleaseCapture();
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_CLOSE | WM_DESTROY => {
            if let Ok(mut guard) = REGION.lock() {
                if let Some(state) = guard.as_mut() {
                    state.done = true;
                }
            }
            let _ = ReleaseCapture();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn render_current(hwnd: HWND) {
    let vs = virtual_screen();
    render_region(hwnd, (vs.right - vs.left).max(1), (vs.bottom - vs.top).max(1));
}

fn stamp_dark_pill(
    dst: &mut [u32],
    dst_w: i32,
    dst_h: i32,
    cx: i32,
    top_y: i32,
    text: &str,
    font: HFONT,
    scale: f32,
) {
    let s = scale.max(1.0);
    let pad_x = (12.0 * s).round() as i32;
    let pill_h = (28.0 * s).round() as i32;
    let Some(measure_probe) = DibCanvas::new(8, 8) else { return };
    let (tw, _) = measure_probe.measure_text(font, text);
    drop(measure_probe);
    let pill_w = (tw + pad_x * 2).max(40);
    let Some(mut pill) = DibCanvas::new(pill_w, pill_h) else { return };

    pill.surface.fill((22, 24, 28));
    pill.flush_pixels();
    pill.draw_text(
        font,
        text,
        RECT { left: 0, top: 0, right: pill_w, bottom: pill_h },
        (247, 244, 238),
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
    pill.read_back_pixels();

    // 圆角裁切并用 premul alpha 贴进全屏遮罩
    let left = (cx - pill_w / 2).clamp(4, (dst_w - pill_w - 4).max(4));
    let top = top_y.clamp(4, (dst_h - pill_h - 4).max(4));
    let r = pill_h as f32 * 0.5;
    for py in 0..pill_h {
        let dy = top + py;
        if dy < 0 || dy >= dst_h {
            continue;
        }
        for px in 0..pill_w {
            let dx = left + px;
            if dx < 0 || dx >= dst_w {
                continue;
            }
            let sd = ui::sdf_round_rect(px as f32 + 0.5, py as f32 + 0.5, 0.0, 0.0, pill_w as f32, pill_h as f32, r);
            let cov = (0.5 - sd).clamp(0.0, 1.0);
            if cov <= 0.002 {
                continue;
            }
            let a = (cov * 232.0).round().clamp(0.0, 255.0) as u32;
            let src = pill.surface.pixels[(py * pill_w + px) as usize];
            let sr = ((src >> 16) & 0xFF) * a / 255;
            let sg = ((src >> 8) & 0xFF) * a / 255;
            let sb = (src & 0xFF) * a / 255;
            dst[(dy * dst_w + dx) as usize] = (a << 24) | (sr << 16) | (sg << 8) | sb;
        }
    }
}

fn render_region(hwnd: HWND, width: i32, height: i32) {
    let Ok(mut guard) = REGION.lock() else { return };
    let Some(state) = guard.as_mut() else { return };
    let origin_x = state.origin_x;
    let origin_y = state.origin_y;
    let active_monitor = state.active_monitor;
    let scale = state.scale;
    let font_pill = state.font_pill;
    let rect = region_rect(state);
    let (w, h) = (width as usize, height as usize);
    if state.pixels.len() != w * h {
        state.pixels.resize(w * h, 0);
    }
    let pixels = &mut state.pixels;

    let dim = ui::pack_premul((12, 14, 18), 116);
    pixels.fill(dim);

    if let Some(rect) = rect {
        let x1 = (rect.left - origin_x).max(0) as usize;
        let y1 = (rect.top - origin_y).max(0) as usize;
        let x2 = ((rect.right - origin_x).min(width)) as usize;
        let y2 = ((rect.bottom - origin_y).min(height)) as usize;
        // alpha=1 保持区域视觉通透同时阻止点击穿透。
        let clear = 1u32 << 24;
        for y in y1..y2 {
            let row = y * w;
            pixels[row + x1..row + x2].fill(clear);
        }

        let dark_edge = ui::pack_premul((18, 20, 24), 210);
        let accent = ui::pack_premul((232, 36, 44), 255);
        let bracket = ui::pack_premul(ui::CANVAS, 255);

        let draw_box = |pixels: &mut [u32], bx1: usize, by1: usize, bx2: usize, by2: usize, color: u32| {
            if bx1 >= bx2 || by1 >= by2 {
                return;
            }
            for x in bx1..bx2 {
                if by1 < h {
                    pixels[by1 * w + x] = color;
                }
                if by2 - 1 < h {
                    pixels[(by2 - 1) * w + x] = color;
                }
            }
            for y in by1..by2 {
                if bx1 < w {
                    pixels[y * w + bx1] = color;
                }
                if bx2 - 1 < w {
                    pixels[y * w + bx2 - 1] = color;
                }
            }
        };

        // 外衬 1px 深边 + 2px 录制红框
        if x1 > 0 && y1 > 0 && x2 < w && y2 < h {
            draw_box(pixels, x1 - 1, y1 - 1, x2 + 1, y2 + 1, dark_edge);
        }
        draw_box(pixels, x1, y1, x2, y2, accent);
        if x2 - x1 > 4 && y2 - y1 > 4 {
            draw_box(pixels, x1 + 1, y1 + 1, x2 - 1, y2 - 1, accent);
        }

        // 四角 14px 亮色取景角标
        let arm = 14usize.min((x2 - x1) / 3).min((y2 - y1) / 3);
        let bt = 3usize;
        if arm >= 4 {
            for t in 0..bt {
                for x in x1..(x1 + arm).min(w) {
                    pixels[(y1 + t) * w + x] = bracket;
                    pixels[(y2 - 1 - t) * w + x] = bracket;
                }
                for x in x2.saturating_sub(arm)..x2 {
                    pixels[(y1 + t) * w + x] = bracket;
                    pixels[(y2 - 1 - t) * w + x] = bracket;
                }
                for y in y1..(y1 + arm).min(h) {
                    pixels[y * w + (x1 + t)] = bracket;
                    pixels[y * w + (x2 - 1 - t)] = bracket;
                }
                for y in y2.saturating_sub(arm)..y2 {
                    pixels[y * w + (x1 + t)] = bracket;
                    pixels[y * w + (x2 - 1 - t)] = bracket;
                }
            }
        }

        let rw = rect.right - rect.left;
        let rh = rect.bottom - rect.top;
        let label = format!("{rw} × {rh}");
        let pill_h = (28.0 * scale.max(1.0)).round() as i32;
        let cx = ((x1 + x2) / 2) as i32;
        let label_y = if (y2 as i32) + 8 + pill_h < height {
            y2 as i32 + 8
        } else if (y1 as i32) - 8 - pill_h > 4 {
            y1 as i32 - 8 - pill_h
        } else {
            y1 as i32 + 8
        };
        stamp_dark_pill(pixels, width, height, cx, label_y, &label, font_pill, scale);
    } else {
        let mon_cx = (active_monitor.left + active_monitor.right) / 2 - origin_x;
        let mon_top = active_monitor.top - origin_y + (20.0 * scale.max(1.0)).round() as i32;
        stamp_dark_pill(
            pixels,
            width,
            height,
            mon_cx,
            mon_top,
            "拖动框选录制区域 · 右键或 Esc 取消",
            font_pill,
            scale,
        );
    }

    present_layered(hwnd, origin_x, origin_y, width, height, pixels);
}

/// 用 UpdateLayeredWindow 把 premultiplied BGRA 像素贴到分层窗口上。
pub fn present_layered(hwnd: HWND, x: i32, y: i32, width: i32, height: i32, pixels: &[u32]) {
    if width <= 0 || height <= 0 || pixels.len() < (width as usize) * (height as usize) {
        return;
    }
    unsafe {
        let screen_dc = windows::Win32::Graphics::Gdi::GetDC(None);
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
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
        let Ok(bitmap) = CreateDIBSection(Some(mem_dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return;
        };
        if !bits.is_null() {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u32, pixels.len());
        }
        let old = SelectObject(mem_dc, HGDIOBJ(bitmap.0));
        let dst = POINT { x, y };
        let size = windows::Win32::Foundation::SIZE { cx: width, cy: height };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 1,
        };
        let _ = UpdateLayeredWindow(
            hwnd,
            Some(screen_dc),
            Some(&dst),
            Some(&size),
            Some(mem_dc),
            Some(&src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        SelectObject(mem_dc, old);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
    }
}

#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn render_picker_preview() -> Option<ui::Surface> {
    let scale = 1.0f32;
    let dpi = 96i32;
    let w = 544i32;
    let h = 464i32;
    let font_title = ui::make_font(dpi, 18.0, 700, false);
    let font_sub = ui::make_font(dpi, 12.5, 400, false);
    let font_row = ui::make_font(dpi, 13.5, 600, false);
    let font_row_sub = ui::make_font(dpi, 11.5, 400, false);
    let font_btn = ui::make_font(dpi, 13.0, 600, false);

    let rows = [
        PickerRow {
            choice: TargetChoice::Monitor(0),
            glyph: GlyphKind::Monitor,
            title: "显示器 1 · 主显示器".to_string(),
            subtitle: "1920 × 1080 · 240 Hz".to_string(),
            thumb: None,
        },
        PickerRow {
            choice: TargetChoice::Monitor(1),
            glyph: GlyphKind::Monitor,
            title: "显示器 2".to_string(),
            subtitle: "2560 × 1440 · 144 Hz".to_string(),
            thumb: None,
        },
        PickerRow {
            choice: TargetChoice::Window { hwnd: HWND::default(), title: String::new() },
            glyph: GlyphKind::Window,
            title: "RECFrame — 项目文档与发布说明".to_string(),
            subtitle: "窗口 · 1426 × 732".to_string(),
            thumb: None,
        },
        PickerRow {
            choice: TargetChoice::Window { hwnd: HWND::default(), title: String::new() },
            glyph: GlyphKind::Window,
            title: "Windows PowerShell".to_string(),
            subtitle: "窗口 · 1180 × 720".to_string(),
            thumb: None,
        },
    ];
    let mut out = DibCanvas::new(w, h)?;
    paint_picker_surface(&mut out, font_title, font_sub, scale);
    for (i, row) in rows.iter().enumerate() {
        let r = RECT {
            left: 25,
            top: 81 + (i as i32) * 60,
            right: 544 - 25,
            bottom: 81 + ((i as i32) + 1) * 60,
        };
        draw_picker_row(out.preview_hdc(), r, row, i == 0, false, font_row, font_row_sub, scale);
    }
    ui::draw_button(
        out.preview_hdc(),
        RECT { left: 24, top: 412, right: 136, bottom: 446 },
        "框选区域…",
        font_btn,
        ButtonStyle::Secondary,
        false,
        false,
        false,
        false,
        ui::CANVAS,
        scale,
    );
    ui::draw_button(
        out.preview_hdc(),
        RECT { left: 544 - 24 - 96 - 10 - 92, top: 412, right: 544 - 24 - 96 - 10, bottom: 446 },
        "取消",
        font_btn,
        ButtonStyle::Secondary,
        false,
        false,
        false,
        false,
        ui::CANVAS,
        scale,
    );
    ui::draw_button(
        out.preview_hdc(),
        RECT { left: 544 - 24 - 96, top: 412, right: 544 - 24, bottom: 446 },
        "开始录制",
        font_btn,
        ButtonStyle::Primary,
        false,
        false,
        false,
        false,
        ui::CANVAS,
        scale,
    );
    out.read_back_pixels();
    let out_surface = ui::Surface {
        width: out.surface.width,
        height: out.surface.height,
        pixels: out.surface.pixels.clone(),
    };

    unsafe {
        for f in [font_title, font_sub, font_row, font_row_sub, font_btn] {
            let _ = DeleteObject(HGDIOBJ(f.0));
        }
    }
    Some(out_surface)
}
