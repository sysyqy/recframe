//! 摄像头设备枚举与后台采集（Media Foundation SourceReader）。
//!
//! 仅在用户开启「录制摄像头画中画」时启动后台线程；无设备或被占用时安全降级，绝不中断录屏。

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use recframe_core::error::{Error, Result};
use recframe_core::log;
use windows::core::GUID;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED};

use crate::win::fail;

#[derive(Clone, Debug)]
pub struct CameraDevice {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default)]
pub struct CameraFrame {
    pub seq: u64,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}

/// 枚举本机可用视频采集设备（无设备时返回空列表）。
pub fn list_cameras() -> Vec<CameraDevice> {
    let mut list = Vec::new();
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let res = unsafe { enum_devices_inner() };
    if let Ok(devices) = res {
        list = devices;
    }
    list
}

unsafe fn enum_devices_inner() -> Result<Vec<CameraDevice>> {
    let mut attrs: Option<IMFAttributes> = None;
    MFCreateAttributes(&mut attrs, 1).map_err(fail("创建摄像头枚举属性"))?;
    let attrs = attrs.ok_or_else(|| Error::message("创建摄像头枚举属性", "返回空对象"))?;
    attrs
        .SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)
        .map_err(fail("设置摄像头枚举类型"))?;

    let mut raw_ptr: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    if let Err(err) = MFEnumDeviceSources(&attrs, &mut raw_ptr, &mut count) {
        log::info(format!("枚举摄像头失败：{err}"));
        return Ok(Vec::new());
    }
    if raw_ptr.is_null() || count == 0 {
        return Ok(Vec::new());
    }
    let slice = std::slice::from_raw_parts(raw_ptr, count as usize);
    let mut out = Vec::with_capacity(count as usize);
    for item in slice {
        if let Some(activate) = item.as_ref() {
            let name = get_mf_string(activate, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)
                .unwrap_or_else(|| format!("摄像头 {}", out.len() + 1));
            let id = get_mf_string(activate, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK)
                .unwrap_or_else(|| name.clone());
            out.push(CameraDevice { id, name });
        }
    }
    for item in std::slice::from_raw_parts_mut(raw_ptr, count as usize) {
        drop(item.take());
    }
    CoTaskMemFree(Some(raw_ptr as *const c_void));
    Ok(out)
}

unsafe fn get_mf_string(activate: &IMFActivate, key: &GUID) -> Option<String> {
    let mut buf = [0u16; 256];
    let mut len = 0u32;
    activate.GetString(key, &mut buf, Some(&mut len)).ok()?;
    let n = (len as usize).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..n]);
    let trimmed = s.trim_end_matches('\0').trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub struct CameraFeed {
    latest: Arc<Mutex<CameraFrame>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl CameraFeed {
    /// 启动摄像头后台采集线程；返回句柄供 GPU 合成器按需拉取最新帧。
    pub fn start(device_id: String, mirror: bool) -> Self {
        let latest = Arc::new(Mutex::new(CameraFrame::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let worker_latest = latest.clone();
        let worker_stop = stop.clone();
        let handle = thread::Builder::new()
            .name("recframe-camera".to_string())
            .spawn(move || {
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                if let Err(err) = unsafe { run_camera_loop(&device_id, mirror, &worker_latest, &worker_stop) } {
                    log::info(format!("摄像头采集不可用，已降级为纯录屏：{err}"));
                }
                unsafe { CoUninitialize() };
            })
            .ok();
        Self { latest, stop, handle }
    }

    pub fn shared_frame(&self) -> Arc<Mutex<CameraFrame>> {
        self.latest.clone()
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for CameraFeed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

unsafe fn activate_camera(device_id: &str) -> Result<(IMFMediaSource, String)> {
    let mut attrs: Option<IMFAttributes> = None;
    MFCreateAttributes(&mut attrs, 1).map_err(fail("创建摄像头属性"))?;
    let attrs = attrs.ok_or_else(|| Error::message("创建摄像头属性", "返回空对象"))?;
    attrs
        .SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)
        .map_err(fail("设置摄像头类型"))?;

    let mut raw_ptr: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    MFEnumDeviceSources(&attrs, &mut raw_ptr, &mut count).map_err(fail("枚举摄像头设备"))?;
    if raw_ptr.is_null() || count == 0 {
        return Err(Error::message("打开摄像头", "未检测到可用摄像头"));
    }
    let slice = std::slice::from_raw_parts_mut(raw_ptr, count as usize);
    let mut chosen: Option<(IMFActivate, String)> = None;
    let mut first: Option<(IMFActivate, String)> = None;
    for slot in slice.iter_mut() {
        let Some(act) = slot.take() else { continue };
        let name = get_mf_string(&act, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME).unwrap_or_else(|| "摄像头".to_string());
        let id = get_mf_string(&act, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK).unwrap_or_default();
        if !device_id.is_empty() && (id == device_id || name == device_id) {
            chosen = Some((act, name));
            break;
        }
        if first.is_none() {
            first = Some((act, name));
        }
    }
    for slot in slice.iter_mut() {
        drop(slot.take());
    }
    CoTaskMemFree(Some(raw_ptr as *const c_void));

    let (activate, name) = chosen.or(first).ok_or_else(|| Error::message("打开摄像头", "未找到可用摄像头"))?;
    let source: IMFMediaSource = activate.ActivateObject().map_err(fail("激活摄像头设备"))?;
    Ok((source, name))
}

unsafe fn query_reader_format(reader: &IMFSourceReader) -> (u32, u32, i32) {
    let Ok(mt) = reader.GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32) else {
        return (640, 480, 640 * 4);
    };
    let size = mt.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or((640u64 << 32) | 480);
    let w = (size >> 32).max(2) as u32;
    let h = (size & 0xFFFF_FFFF).max(2) as u32;
    let stride = mt.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|v| v as i32).unwrap_or((w * 4) as i32);
    (w, h, stride)
}

unsafe fn run_camera_loop(
    device_id: &str,
    mirror: bool,
    latest: &Arc<Mutex<CameraFrame>>,
    stop: &Arc<AtomicBool>,
) -> Result<()> {
    let _ = MFStartup(MF_VERSION, MFSTARTUP_LITE);
    let (source, name) = activate_camera(device_id)?;
    let mut reader_attrs: Option<IMFAttributes> = None;
    let _ = MFCreateAttributes(&mut reader_attrs, 1);
    if let Some(ra) = reader_attrs.as_ref() {
        let _ = ra.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);
    }
    let reader = MFCreateSourceReaderFromMediaSource(&source, reader_attrs.as_ref())
        .map_err(fail("创建摄像头读取器"))?;

    let stream_idx = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    let rgb32 = MFCreateMediaType().map_err(fail("创建摄像头输出格式"))?;
    rgb32.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(fail("设置摄像头媒体类型"))?;
    rgb32.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(fail("设置摄像头像素格式"))?;
    reader
        .SetCurrentMediaType(stream_idx, None, &rgb32)
        .map_err(fail("切换摄像头 RGB32 输出"))?;

    let (mut w, mut h, mut stride) = query_reader_format(&reader);
    log::info(format!("摄像头已启动：{name}，{w}×{h}，镜像={}", if mirror { "开" } else { "关" }));

    let mut scratch = Vec::<u32>::new();
    let mut seq = 0u64;

    while !stop.load(Ordering::Relaxed) {
        let mut flags = 0u32;
        let mut sample: Option<IMFSample> = None;
        let hr = reader.ReadSample(stream_idx, 0, None, Some(&mut flags), None, Some(&mut sample));
        if hr.is_err() {
            thread::sleep(Duration::from_millis(16));
            continue;
        }
        if (flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32) != 0 {
            let (nw, nh, ns) = query_reader_format(&reader);
            w = nw;
            h = nh;
            stride = ns;
        }
        if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
            break;
        }
        let Some(sample) = sample else {
            thread::sleep(Duration::from_millis(8));
            continue;
        };
        let Ok(buffer) = sample.ConvertToContiguousBuffer() else { continue };
        let mut data_ptr: *mut u8 = std::ptr::null_mut();
        let mut cur_len = 0u32;
        if buffer.Lock(&mut data_ptr, None, Some(&mut cur_len)).is_err() || data_ptr.is_null() {
            continue;
        }
        let needed_len = (w as usize) * (h as usize);
        if scratch.len() != needed_len {
            scratch.resize(needed_len, 0xFF00_0000);
        }
        let abs_stride = stride.unsigned_abs() as usize;
        let row_bytes = (w as usize) * 4;
        if abs_stride >= row_bytes && cur_len as usize >= abs_stride * (h as usize) {
            let bottom_up = stride < 0;
            for dst_y in 0..h as usize {
                let src_y = if bottom_up { h as usize - 1 - dst_y } else { dst_y };
                let src_row = std::slice::from_raw_parts(data_ptr.add(src_y * abs_stride) as *const u32, w as usize);
                let dst_row = &mut scratch[dst_y * w as usize..(dst_y + 1) * w as usize];
                if mirror {
                    for x in 0..w as usize {
                        dst_row[x] = src_row[w as usize - 1 - x] | 0xFF00_0000;
                    }
                } else {
                    for x in 0..w as usize {
                        dst_row[x] = src_row[x] | 0xFF00_0000;
                    }
                }
            }
            seq = seq.wrapping_add(1);
            if let Ok(mut guard) = latest.lock() {
                guard.seq = seq;
                guard.width = w;
                guard.height = h;
                std::mem::swap(&mut guard.pixels, &mut scratch);
                scratch.resize(needed_len, 0xFF00_0000);
            }
        }
        let _ = buffer.Unlock();
    }

    let _ = source.Shutdown();
    log::info(format!("摄像头已关闭：{name}"));
    Ok(())
}
