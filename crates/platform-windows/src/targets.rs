//! 录制目标：枚举显示器与窗口，解析保存的目标，以及“每次询问”的选择窗口和区域框选。

use std::sync::Mutex;

use recframe_core::error::{Error, Result};
use recframe_core::log;
use recframe_core::settings::SavedTarget;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW, MonitorFromPoint, BITMAPINFO, BITMAPINFOHEADER,
    BLENDFUNCTION, AC_SRC_OVER, BI_RGB, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
    DEVMODEW, DIB_RGB_COLORS, ENUM_CURRENT_SETTINGS, HDC, HFONT, HGDIOBJ, HMONITOR, MONITORINFO, MONITORINFOEXW,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetKeyState, ReleaseCapture, SetCapture, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetSystemMetrics, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsDialogMessageW,
    IsIconic, IsWindowVisible, LoadCursorW, PostMessageW, RegisterClassExW, SendMessageW, SetForegroundWindow,
    ShowWindow, TranslateMessage, UpdateLayeredWindow, GWL_EXSTYLE, HMENU, IDC_ARROW,     LB_GETCURSEL, LB_SETCURSEL, MONITORINFOF_PRIMARY, MSG, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SW_HIDE, SW_SHOW, ULW_ALPHA, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONUP, WM_SETFONT, WNDCLASSEXW,
    WS_BORDER, WS_CAPTION, WS_CHILD, WS_EX_CLIENTEDGE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_MINIMIZEBOX,
    WS_OVERLAPPED, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

use windows::Win32::UI::WindowsAndMessaging::{LB_ADDSTRING, WINDOW_STYLE};

use crate::win::wide;

const PICKER_CLASS: &str = "RecFrameTargetPicker";
const REGION_CLASS: &str = "RecFrameRegionPicker";
const ID_LIST: i32 = 101;
const ID_REGION: usize = 201;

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

// HWND 只在界面线程上使用；放进全局状态里需要让编译器知道这一点。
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
    /// 采集项内部的裁剪区域。显示器与区域是相对显示器左上角，窗口是相对窗口内容。
    pub source_rect: RECT,
    /// 桌面上对应的矩形（物理像素），用来摆录制边框。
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
            if hz >= 24 && hz <= 360 {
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
            | "RecFrameTrayWindow"
            | "RecFrameSettings"
            | "RecFrameOverlay"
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
            // 采集项属于包含区域中心的显示器，裁剪框要换算到那块显示器的坐标。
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
// 每次询问：目标选择窗口
// ---------------------------------------------------------------------------

struct PickerState {
    items: Vec<TargetChoice>,
    result: Option<TargetChoice>,
    done: bool,
}

static PICKER: Mutex<Option<PickerState>> = Mutex::new(None);

/// 弹出目标选择窗口，返回用户选中的目标；取消时返回 None。
pub fn ask(owner: HWND, last: Option<&TargetChoice>) -> Option<TargetChoice> {
    let monitors = monitors();
    let windows = windows();
    let mut items = Vec::new();
    for monitor in &monitors {
        items.push(TargetChoice::Monitor(monitor.index));
    }
    for window in &windows {
        items.push(TargetChoice::Window { hwnd: window.hwnd, title: window.title.clone() });
    }

    if let Ok(mut guard) = PICKER.lock() {
        *guard = Some(PickerState { items: items.clone(), result: None, done: false });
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

        let dpi = dpi_for_system();
        let scale = |value: i32| -> i32 { value * dpi / 96 };
        let client_w = scale(560);
        let client_h = scale(440);
        let mut frame = RECT { left: 0, top: 0, right: client_w, bottom: client_h };
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let _ = windows::Win32::UI::WindowsAndMessaging::AdjustWindowRectEx(
            &mut frame,
            style,
            false,
            WINDOW_EX_STYLE(0),
        );
        let title = wide("RecFrame · 选择录制目标");
        let picker = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            style,
            ((GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_CXSCREEN) - (frame.right - frame.left)) / 2).max(0),
            ((GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_CYSCREEN) - (frame.bottom - frame.top)) / 2).max(0),
            frame.right - frame.left,
            frame.bottom - frame.top,
            Some(owner),
            None,
            Some(HINSTANCE(module.0)),
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(_) => return None,
        };

        let font = make_font(dpi, 9, 400);
        let label_class = wide("STATIC");
        let label_text = wide("选择这次要录制的显示器或窗口，然后点“开始录制”：");
        let label = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(label_class.as_ptr()),
            PCWSTR(label_text.as_ptr()),
            WS_CHILD | WS_VISIBLE,
            scale(20),
            scale(16),
            client_w - scale(40),
            scale(22),
            Some(picker),
            None,
            Some(HINSTANCE(module.0)),
            None,
        )
        .unwrap_or_default();
        SendMessageW(label, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(0)));

        let list_class = wide("LISTBOX");
        let list = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            PCWSTR(list_class.as_ptr()),
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WS_VSCROLL | WS_TABSTOP | WS_BORDER | WINDOW_STYLE(windows::Win32::UI::WindowsAndMessaging::LBS_NOTIFY as u32),
            scale(20),
            scale(44),
            client_w - scale(40),
            scale(300),
            Some(picker),
            Some(HMENU(ID_LIST as *mut core::ffi::c_void)),
            Some(HINSTANCE(module.0)),
            None,
        )
        .unwrap_or_default();
        SendMessageW(list, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(0)));
        for item in &items {
            let text = match item {
                TargetChoice::Monitor(index) => monitors
                    .get(*index)
                    .map(|m| m.describe())
                    .unwrap_or_else(|| format!("显示器 {}", index + 1)),
                TargetChoice::Window { title, .. } => format!("窗口：{title}"),
                TargetChoice::Region { .. } => String::new(),
            };
            let text = truncate(&text, 70);
            let wide_text = wide(&text);
            SendMessageW(
                list,
                LB_ADDSTRING,
                Some(WPARAM(0)),
                Some(LPARAM(wide_text.as_ptr() as isize)),
            );
        }
        // 默认选中上一次的目标（如果能找到）。
        let mut initial = 0usize;
        if let Some(last) = last {
            for (index, item) in items.iter().enumerate() {
                let same = match (last, item) {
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

        let button_class = wide("BUTTON");
        let region_text = wide("框选区域…");
        let region_btn = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(button_class.as_ptr()),
            PCWSTR(region_text.as_ptr()),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            scale(20),
            scale(356),
            scale(110),
            scale(30),
            Some(picker),
            Some(HMENU(ID_REGION as *mut core::ffi::c_void)),
            Some(HINSTANCE(module.0)),
            None,
        )
        .unwrap_or_default();
        let ok_text = wide("开始录制");
        let ok_btn = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(button_class.as_ptr()),
            PCWSTR(ok_text.as_ptr()),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(windows::Win32::UI::WindowsAndMessaging::BS_DEFPUSHBUTTON as u32),
            client_w - scale(20 + 110 + 10 + 110),
            scale(356),
            scale(110),
            scale(30),
            Some(picker),
            Some(HMENU(1 as *mut core::ffi::c_void)),
            Some(HINSTANCE(module.0)),
            None,
        )
        .unwrap_or_default();
        let cancel_text = wide("取消");
        let cancel_btn = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(button_class.as_ptr()),
            PCWSTR(cancel_text.as_ptr()),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            client_w - scale(20 + 110),
            scale(356),
            scale(110),
            scale(30),
            Some(picker),
            Some(HMENU(2 as *mut core::ffi::c_void)),
            Some(HINSTANCE(module.0)),
            None,
        )
        .unwrap_or_default();
        for control in [region_btn, ok_btn, cancel_btn] {
            SendMessageW(control, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(0)));
        }

        let _ = ShowWindow(picker, SW_SHOW);
        let _ = SetForegroundWindow(picker);
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(list));

        let mut message = MSG::default();
        loop {
            let code = GetMessageW(&mut message, None, 0, 0);
            if code.0 <= 0 {
                break;
            }
            if IsDialogMessageW(picker, &message).as_bool() {
                // 回车、Esc、Tab 已经由对话框处理。
            } else {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            let done = PICKER.lock().ok().and_then(|guard| guard.as_ref().map(|state| state.done)).unwrap_or(true);
            if done {
                break;
            }
        }
        let result = PICKER
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
            .and_then(|state| state.result);
        if !picker.0.is_null() {
            let _ = DestroyWindow(picker);
        }
        let _ = DeleteObject(font.into());
        log::info(format!("目标选择：{}", result.as_ref().map(|r| r.describe()).unwrap_or_else(|| "已取消".to_string())));
        result
    }
}

unsafe extern "system" fn picker_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if id == ID_LIST as i32 && code == windows::Win32::UI::WindowsAndMessaging::LBN_DBLCLK {
                confirm_picker(hwnd);
                return LRESULT(0);
            }
            if id == ID_REGION as i32 {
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
        let Ok(list) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(hwnd), ID_LIST) else {
            return;
        };
        let index = SendMessageW(list, LB_GETCURSEL, Some(WPARAM(0)), Some(LPARAM(0))).0;
        if index < 0 {
            return;
        }
        let choice = PICKER
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().and_then(|state| state.items.get(index as usize).cloned()));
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

fn dpi_for_system() -> i32 {
    unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() as i32 }
}

fn make_font(dpi: i32, points: i32, weight: i32) -> HFONT {
    unsafe {
        let height = -((points * dpi + 36) / 72);
        let face = wide("Microsoft YaHei UI");
        windows::Win32::Graphics::Gdi::CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            windows::Win32::Graphics::Gdi::DEFAULT_CHARSET,
            windows::Win32::Graphics::Gdi::OUT_DEFAULT_PRECIS,
            windows::Win32::Graphics::Gdi::CLIP_DEFAULT_PRECIS,
            windows::Win32::Graphics::Gdi::CLEARTYPE_QUALITY,
            0u32,
            PCWSTR(face.as_ptr()),
        )
    }
}

// ---------------------------------------------------------------------------
// 区域框选：全屏半透明遮罩，拖一个矩形
// ---------------------------------------------------------------------------

struct RegionState {
    origin_x: i32,
    origin_y: i32,
    start: Option<(i32, i32)>,
    current: (i32, i32),
    result: Option<RECT>,
    done: bool,
}

static REGION: Mutex<Option<RegionState>> = Mutex::new(None);

/// 让用户拖一个矩形，返回桌面坐标（物理像素）；Esc、右键或太小都算取消。
pub fn pick_region(owner: HWND) -> Option<RECT> {
    let vs = virtual_screen();
    let width = (vs.right - vs.left).max(1);
    let height = (vs.bottom - vs.top).max(1);
    if let Ok(mut guard) = REGION.lock() {
        *guard = Some(RegionState {
            origin_x: vs.left,
            origin_y: vs.top,
            start: None,
            current: (vs.left, vs.top),
            result: None,
            done: false,
        });
    }
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        let class = wide(REGION_CLASS);
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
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
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            PCWSTR(class.as_ptr()),
            PCWSTR(class.as_ptr()),
            WS_POPUP,
            vs.left,
            vs.top,
            width,
            height,
            Some(owner),
            None,
            Some(HINSTANCE(module.0)),
            None,
        )
        .ok()?;
        let _ = ShowWindow(hwnd, SW_SHOW);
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
            .and_then(|state| state.result);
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
            let rect = if let Ok(mut guard) = REGION.lock() {
                if let Some(state) = guard.as_mut() {
                    let mut point = POINT::default();
                    if GetCursorPos(&mut point).is_ok() {
                        let (x, y) = clamp_to_vs(point.x, point.y);
                        if state.start.is_some() {
                            state.current = (x, y);
                        }
                    }
                    let rect = region_rect(state);
                    state.result = rect;
                    state.done = true;
                    rect
                } else {
                    None
                }
            } else {
                None
            };
            let _ = rect;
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

fn render_region(hwnd: HWND, width: i32, height: i32) {
    let (origin_x, origin_y, rect) = {
        let Ok(guard) = REGION.lock() else { return };
        let Some(state) = guard.as_ref() else { return };
        (state.origin_x, state.origin_y, region_rect(state))
    };
    let (w, h) = (width as usize, height as usize);
    let mut pixels = vec![0u32; w * h];
    // 整体压暗：premultiplied BGRA，黑色 + 透明度 96/255。
    let dim = 96u32 << 24;
    pixels.fill(dim);
    if let Some(rect) = rect {
        let x1 = (rect.left - origin_x).max(0) as usize;
        let y1 = (rect.top - origin_y).max(0) as usize;
        let x2 = ((rect.right - origin_x).min(width)) as usize;
        let y2 = ((rect.bottom - origin_y).min(height)) as usize;
        let clear = 24u32 << 24;
        for y in y1..y2 {
            let row = y * w;
            for x in x1..x2 {
                pixels[row + x] = clear;
            }
        }
        // 边框：偏蓝灰，premultiplied。
        let (r, g, b) = (49u32, 95u32, 140u32);
        let border = (255u32 << 24) | (r << 16) | (g << 8) | b;
        let thickness = 2usize;
        for t in 0..thickness {
            for x in x1..x2 {
                if y1 + t < h {
                    pixels[(y1 + t) * w + x] = border;
                }
                if y2 > t {
                    pixels[(y2 - 1 - t) * w + x] = border;
                }
            }
            for y in y1..y2 {
                if x1 + t < w {
                    pixels[y * w + x1 + t] = border;
                }
                if x2 > t {
                    pixels[y * w + x2 - 1 - t] = border;
                }
            }
        }
    }
    present_layered(hwnd, origin_x, origin_y, width, height, &pixels);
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
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(mem_dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem_dc);
            windows::Win32::Graphics::Gdi::ReleaseDC(None, screen_dc);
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
        windows::Win32::Graphics::Gdi::ReleaseDC(None, screen_dc);
    }
}

/// 给其他模块复用的缩放与字体构造。
pub fn scaled_font(dpi: i32, points: i32, weight: i32) -> HFONT {
    make_font(dpi, points, weight)
}
