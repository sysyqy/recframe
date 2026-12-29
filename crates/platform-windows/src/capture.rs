//! 显卡设备、Windows Graphics Capture 采集、GPU 色彩转换（BGRA → NV12）、缩放与纹理池复用。
//!
//! 帧回调在 WGC 的线程池线程上执行：从固定大小的纹理池取槽位，通过 D3D11 视频处理器
//! 完成裁剪/缩放并直接输出 NV12，再交给写入线程。静止补帧直接复用上一张已转换的纹理。

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use recframe_core::error::{Error, Result};
use recframe_core::log;
use windows::core::{factory, IInspectable, Interface, BOOL, PCWSTR};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{CloseHandle, HANDLE, RECT};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11_TEX2D_VPIV, D3D11_TEX2D_VPOV, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, D3D11_VIDEO_PROCESSOR_CAPS,
    D3D11_VIDEO_PROCESSOR_COLOR_SPACE,
    D3D11_VIDEO_PROCESSOR_CONTENT_DESC, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_STREAM,
    D3D11_VPIV_DIMENSION_TEXTURE2D, D3D11_VPOV_DIMENSION_TEXTURE2D, ID3D11Device, ID3D11DeviceContext,
    D3D11_VIDEO_USAGE_OPTIMAL_QUALITY, ID3D11Multithread, ID3D11Resource, ID3D11Texture2D, ID3D11VideoContext,
    ID3D11VideoDevice, ID3D11VideoProcessor, ID3D11VideoProcessorEnumerator, ID3D11VideoProcessorInputView,
    ID3D11VideoProcessorOutputView,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_RATIONAL, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, SetWaitableTimer, WaitForSingleObject, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
    TIMER_ALL_ACCESS,
};
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

use crate::recorder::Msg;
use crate::targets::{ResolvedTarget, TargetKind};
use crate::win::{fail, qpc_frequency, qpc_now, qpc_to_100ns, Threaded};

/// 帧池缓冲数（三缓冲，避免 240Hz 下 WGC 帧池饥饿）。
const POOL_BUFFERS: i32 = 3;
/// 活跃更新期到达 CFR 网格边界时，最多微等 2ms 迎接即将跨越边界的新帧。
const PHASE_GRACE_US: u64 = 2_000;
/// 调度抖动后单轮最多连续补追的槽位数，防止雪崩堆积。
const MAX_CATCHUP_PER_TICK: u32 = 2;
/// 样本纹理池固定容量，收紧至 8 降低录制峰值显存与共享内存。
const POOL_SLOTS: usize = 8;
/// DXGI_ADAPTER_DESC1.Flags 里的软件显卡标记。
const DXGI_ADAPTER_FLAG_SOFTWARE: u32 = 2;

/// 采集用的显卡设备，建在目标显示器所在的显卡上。
pub struct GraphicsDevice {
    pub d3d: Threaded<ID3D11Device>,
    pub context: Threaded<ID3D11DeviceContext>,
    pub winrt: IDirect3DDevice,
}

impl GraphicsDevice {
    pub fn for_monitor(monitor: HMONITOR) -> Result<Self> {
        let (adapter, driver_type) = match adapter_for_monitor(monitor)? {
            Some(adapter) => {
                let adapter: IDXGIAdapter = adapter.cast().map_err(fail("转换显卡接口"))?;
                (Some(adapter), D3D_DRIVER_TYPE_UNKNOWN)
            }
            None => (None, D3D_DRIVER_TYPE_HARDWARE),
        };
        let mut d3d = None;
        let mut context = None;
        unsafe {
            D3D11CreateDevice(
                adapter.as_ref(),
                driver_type,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                Some(&mut context),
            )
        }
        .map_err(fail("创建 D3D11 设备"))?;
        let d3d = d3d.ok_or_else(|| Error::message("创建 D3D11 设备", "返回空设备"))?;
        let context = context.ok_or_else(|| Error::message("创建 D3D11 设备", "返回空上下文"))?;
        if let Ok(mt) = d3d.cast::<ID3D11Multithread>() {
            let _ = unsafe { mt.SetMultithreadProtected(true) };
        }
        let dxgi: IDXGIDevice = d3d.cast().map_err(fail("查询 DXGI 设备"))?;
        let inspectable =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }.map_err(fail("创建 WinRT 图形设备"))?;
        let winrt: IDirect3DDevice = inspectable.cast().map_err(fail("转换 WinRT 图形设备"))?;
        Ok(Self { d3d: Threaded(d3d), context: Threaded(context), winrt })
    }
}

fn adapter_for_monitor(monitor: HMONITOR) -> Result<Option<IDXGIAdapter1>> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.map_err(fail("创建 DXGI 工厂"))?;
    let mut index = 0;
    loop {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        index += 1;
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE != 0 {
            continue;
        }
        let mut output_index = 0;
        loop {
            let Ok(output) = (unsafe { adapter.EnumOutputs(output_index) }) else {
                break;
            };
            output_index += 1;
            let Ok(output_desc) = (unsafe { output.GetDesc() }) else {
                continue;
            };
            if output_desc.Monitor == monitor {
                return Ok(Some(adapter));
            }
        }
    }
    Ok(None)
}

pub fn capture_item_for_monitor(monitor: HMONITOR) -> Result<GraphicsCaptureItem> {
    let interop: IGraphicsCaptureItemInterop =
        factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>().map_err(fail("创建采集项工厂"))?;
    unsafe { interop.CreateForMonitor(monitor) }.map_err(fail("按显示器创建采集项"))
}

pub fn capture_item_for_window(hwnd: windows::Win32::Foundation::HWND) -> Result<GraphicsCaptureItem> {
    let interop: IGraphicsCaptureItemInterop =
        factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>().map_err(fail("创建采集项工厂"))?;
    unsafe { interop.CreateForWindow(hwnd) }.map_err(fail("按窗口创建采集项"))
}

pub struct ItemInfo {
    pub item: GraphicsCaptureItem,
    pub frame_width: u32,
    pub frame_height: u32,
    pub source_rect: RECT,
}

pub(crate) fn clamp_source_rect(rect: RECT, src_w: u32, src_h: u32) -> Option<RECT> {
    if src_w < 2 || src_h < 2 {
        return None;
    }
    let max_w = src_w as i32;
    let max_h = src_h as i32;
    let left = rect.left.clamp(0, max_w - 1);
    let top = rect.top.clamp(0, max_h - 1);
    let right = rect.right.clamp(left + 1, max_w);
    let bottom = rect.bottom.clamp(top + 1, max_h);
    Some(RECT { left, top, right, bottom })
}

pub fn create_item(target: &ResolvedTarget) -> Result<ItemInfo> {
    let item = match target.kind {
        TargetKind::Window => {
            let hwnd = target.hwnd.ok_or_else(|| Error::message("创建采集项", "缺少窗口句柄"))?;
            capture_item_for_window(hwnd)?
        }
        TargetKind::Monitor | TargetKind::Region => {
            let hmon = target.hmon.ok_or_else(|| Error::message("创建采集项", "缺少显示器句柄"))?;
            capture_item_for_monitor(hmon)?
        }
    };
    let size = item.Size().map_err(fail("读取采集项尺寸"))?;
    if size.Width < 2 || size.Height < 2 {
        return Err(Error::message("读取采集项尺寸", format!("尺寸异常 {}×{}", size.Width, size.Height)));
    }
    let (frame_width, frame_height) = (size.Width as u32, size.Height as u32);
    let source_rect = match target.kind {
        TargetKind::Monitor | TargetKind::Window => {
            RECT { left: 0, top: 0, right: size.Width, bottom: size.Height }
        }
        TargetKind::Region => clamp_source_rect(target.source_rect, frame_width, frame_height)
            .ok_or_else(|| Error::message("解析录制区域", "区域尺寸异常"))?,
    };
    Ok(ItemInfo { item, frame_width, frame_height, source_rect })
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameCounters {
    pub frames: u64,
    pub dropped: u64,
    pub errors: u64,
    pub duplicated: u64,
}

unsafe fn com_ref_count<T: Interface>(obj: &T) -> u32 {
    let raw = obj.as_raw();
    let vtbl = *(raw as *const *const windows::core::IUnknown_Vtbl);
    ((*vtbl).AddRef)(raw);
    ((*vtbl).Release)(raw)
}

/// 一帧画面的样本：带 D3D11 纹理、MF 媒体缓冲与可选视频处理器输出视图。
pub struct SampleTarget {
    pub buffer: IMFMediaBuffer,
    pub texture: ID3D11Texture2D,
    pub output_view: Option<ID3D11VideoProcessorOutputView>,
    base_buf_refs: u32,
    base_tex_refs: u32,
}

// 同一时刻仅在一个线程（采集帧回调或写入线程）中访问，且 D3D11/MF 对象为 MTA 线程安全。
unsafe impl Send for SampleTarget {}
unsafe impl Sync for SampleTarget {}

impl SampleTarget {
    fn is_free(&self) -> bool {
        unsafe {
            com_ref_count(&self.buffer) <= self.base_buf_refs
                && com_ref_count(&self.texture) <= self.base_tex_refs
        }
    }

    pub fn make_sample(&self) -> Result<IMFSample> {
        unsafe {
            let sample = MFCreateSample().map_err(fail("创建画面样本"))?;
            sample.AddBuffer(&self.buffer).map_err(fail("装填画面样本"))?;
            Ok(sample)
        }
    }
}

/// 持有池中槽位的 RAII 句柄，销毁时自动归还纹理池。
pub struct SampleSlot {
    target: Option<SampleTarget>,
    pool: Arc<Mutex<VecDeque<SampleTarget>>>,
}

impl SampleSlot {
    pub fn make_sample(&self) -> Result<IMFSample> {
        self.target.as_ref().expect("slot target present").make_sample()
    }

    pub fn target(&self) -> &SampleTarget {
        self.target.as_ref().expect("slot target present")
    }
}

impl Drop for SampleSlot {
    fn drop(&mut self) {
        if let Some(target) = self.target.take() {
            if let Ok(mut queue) = self.pool.lock() {
                if queue.len() < POOL_SLOTS {
                    queue.push_back(target);
                }
            }
        }
    }
}

struct Processor {
    enumerator: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
}

struct CameraPipState {
    feed: Arc<Mutex<crate::camera::CameraFrame>>,
    settings: recframe_core::settings::Settings,
    texture: Option<Threaded<ID3D11Texture2D>>,
    input_view: Option<Threaded<ID3D11VideoProcessorInputView>>,
    tex_w: u32,
    tex_h: u32,
    last_seq: u64,
    supported: bool,
}

/// 给帧回调用的样本来源：维护固定容量的纹理池，支持 GPU BGRA → NV12 转换、裁剪缩放与可选摄像头画中画。
pub struct SampleSource {
    context: Threaded<ID3D11DeviceContext>,
    device: Threaded<ID3D11Device>,
    video_device: Threaded<ID3D11VideoDevice>,
    video_context: Threaded<ID3D11VideoContext>,
    processor: Option<Threaded<Processor>>,
    pool: Arc<Mutex<VecDeque<SampleTarget>>>,
    allocated: usize,
    cached_output: Option<Threaded<ID3D11Texture2D>>,
    last_processor_rect: Option<RECT>,
    camera_pip: Option<CameraPipState>,
    pub nv12: bool,
    pub width: u32,
    pub height: u32,
    pub source_rect: RECT,
}

impl SampleSource {
    pub fn new(
        device: &GraphicsDevice,
        frame_width: u32,
        frame_height: u32,
        source_rect: RECT,
        output_width: u32,
        output_height: u32,
        fps: u32,
    ) -> Result<Self> {
        Self::new_with_format(
            device,
            frame_width,
            frame_height,
            source_rect,
            output_width,
            output_height,
            fps,
            true,
        )
    }

    pub fn new_with_format(
        device: &GraphicsDevice,
        frame_width: u32,
        frame_height: u32,
        source_rect: RECT,
        output_width: u32,
        output_height: u32,
        fps: u32,
        prefer_nv12: bool,
    ) -> Result<Self> {
        let video_device: ID3D11VideoDevice =
            device.d3d.0.cast().map_err(fail("查询 D3D11 视频接口"))?;
        let video_context: ID3D11VideoContext =
            device.context.0.cast().map_err(fail("查询 D3D11 视频上下文"))?;

        let rect_width = (source_rect.right - source_rect.left).max(1) as u32;
        let rect_height = (source_rect.bottom - source_rect.top).max(1) as u32;
        let needs_scaling = rect_width != output_width || rect_height != output_height;

        let mut source = Self {
            context: Threaded(device.context.0.clone()),
            device: Threaded(device.d3d.0.clone()),
            video_device: Threaded(video_device),
            video_context: Threaded(video_context),
            processor: None,
            pool: Arc::new(Mutex::new(VecDeque::with_capacity(POOL_SLOTS))),
            allocated: 0,
            cached_output: None,
            last_processor_rect: None,
            camera_pip: None,
            nv12: false,
            width: output_width,
            height: output_height,
            source_rect,
        };

        if prefer_nv12 && output_width % 2 == 0 && output_height % 2 == 0 {
            match source.init_processor(frame_width, frame_height, fps, true) {
                Ok(proc_obj) => {
                    source.processor = Some(Threaded(proc_obj));
                    source.last_processor_rect = Some(source_rect);
                    source.nv12 = true;
                    match source.allocate_one() {
                        Ok(probe) => {
                            if let Ok(mut q) = source.pool.lock() {
                                q.push_back(probe);
                            }
                            source.allocated = 1;
                            log::info(format!(
                                "GPU 色彩管线：{}×{} → {}×{}（NV12 硬件转换）",
                                rect_width, rect_height, output_width, output_height
                            ));
                            return Ok(source);
                        }
                        Err(err) => {
                            log::info(format!("NV12 样本探测不可用，回退 BGRA：{err}"));
                            source.processor = None;
                            source.last_processor_rect = None;
                            source.nv12 = false;
                        }
                    }
                }
                Err(err) => {
                    log::info(format!("NV12 视频处理器不可用，回退 BGRA：{err}"));
                }
            }
        }

        if needs_scaling {
            let proc_obj = source.init_processor(frame_width, frame_height, fps, false)?;
            source.processor = Some(Threaded(proc_obj));
            source.last_processor_rect = Some(source_rect);
            log::info(format!(
                "画面缩放：{}×{} → {}×{}（裁剪 {}×{}）",
                frame_width, frame_height, output_width, output_height, rect_width, rect_height
            ));
        }

        Ok(source)
    }

    fn init_processor(
        &self,
        frame_width: u32,
        frame_height: u32,
        fps: u32,
        nv12: bool,
    ) -> Result<Processor> {
        unsafe {
            let desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: DXGI_RATIONAL { Numerator: fps.max(1), Denominator: 1 },
                InputWidth: frame_width,
                InputHeight: frame_height,
                OutputFrameRate: DXGI_RATIONAL { Numerator: fps.max(1), Denominator: 1 },
                OutputWidth: self.width,
                OutputHeight: self.height,
                Usage: D3D11_VIDEO_USAGE_OPTIMAL_QUALITY,
            };
            let enumerator = self
                .video_device
                .0
                .CreateVideoProcessorEnumerator(&desc)
                .map_err(fail("创建视频处理器枚举"))?;
            let processor = self
                .video_device
                .0
                .CreateVideoProcessor(&enumerator, 0)
                .map_err(fail("创建视频处理器"))?;
            processor_ctx(
                &self.video_context.0,
                &processor,
                Some(self.source_rect),
                self.width,
                self.height,
                nv12,
            );
            Ok(Processor { enumerator, processor })
        }
    }

    /// 启用单 Pass GPU 摄像头画中画合成（仅在驱动支持 MaxStreamStates >= 2 时生效）。
    pub fn enable_camera_pip(
        &mut self,
        feed: Arc<Mutex<crate::camera::CameraFrame>>,
        settings: recframe_core::settings::Settings,
    ) {
        let Some(processor) = self.processor.as_ref() else {
            log::info("当前为纯直拷模式，跳过摄像头画中画合成");
            return;
        };
        let supported = unsafe {
            let mut caps = D3D11_VIDEO_PROCESSOR_CAPS::default();
            processor.0.enumerator.GetVideoProcessorCaps(&mut caps).is_ok() && caps.MaxStreamStates >= 2
        };
        if !supported {
            log::info("显卡视频处理器不支持双流合成，摄像头画中画已降级关闭");
            return;
        }
        self.camera_pip = Some(CameraPipState {
            feed,
            settings,
            texture: None,
            input_view: None,
            tex_w: 0,
            tex_h: 0,
            last_seq: 0,
            supported: true,
        });
    }

    /// 检查摄像头是否有更新帧，确保桌面静止时画中画依然流畅更新。
    pub fn has_new_camera_frame(&self) -> bool {
        let Some(cam) = self.camera_pip.as_ref() else { return false };
        if !cam.supported {
            return false;
        }
        cam.feed
            .lock()
            .map(|g| g.seq != cam.last_seq && g.seq > 0 && g.width > 0 && g.height > 0)
            .unwrap_or(false)
    }

    pub fn set_source_rect(&mut self, rect: RECT) -> Result<()> {
        self.source_rect = rect;
        if let Some(processor) = self.processor.as_ref() {
            unsafe {
                processor_ctx(
                    &self.video_context.0,
                    &processor.0.processor,
                    Some(rect),
                    self.width,
                    self.height,
                    self.nv12,
                );
            }
            self.last_processor_rect = Some(rect);
        }
        Ok(())
    }

    /// 从固定池获取一个空闲样本槽位；仍在被异步编码器持有时跳过或按需分配。
    pub fn acquire(&mut self) -> Result<SampleSlot> {
        if let Ok(mut queue) = self.pool.lock() {
            let len = queue.len();
            for _ in 0..len {
                if let Some(target) = queue.pop_front() {
                    if target.is_free() {
                        return Ok(SampleSlot { target: Some(target), pool: self.pool.clone() });
                    }
                    queue.push_back(target);
                }
            }
        }
        if self.allocated >= POOL_SLOTS {
            return Err(Error::message("申请画面样本", "纹理池已满，写入队列积压"));
        }
        let target = self.allocate_one()?;
        self.allocated += 1;
        Ok(SampleSlot { target: Some(target), pool: self.pool.clone() })
    }

    fn create_output_texture(&self) -> Result<ID3D11Texture2D> {
        unsafe {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: self.width,
                Height: self.height,
                MipLevels: 1,
                ArraySize: 1,
                Format: if self.nv12 { DXGI_FORMAT_NV12 } else { DXGI_FORMAT_B8G8R8A8_UNORM },
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: if self.nv12 {
                    D3D11_BIND_RENDER_TARGET.0 as u32
                } else if self.processor.is_some() {
                    (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32
                } else {
                    0
                },
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut texture = None;
            self.device.0.CreateTexture2D(&desc, None, Some(&mut texture)).map_err(fail("创建帧纹理"))?;
            texture.ok_or_else(|| Error::message("创建帧纹理", "返回空纹理"))
        }
    }

    fn allocate_one(&self) -> Result<SampleTarget> {
        unsafe {
            let texture = self.create_output_texture()?;
            let output_view = if let Some(processor) = self.processor.as_ref() {
                let resource: ID3D11Resource = texture.cast().map_err(fail("转换输出纹理"))?;
                let mut view_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC::default();
                view_desc.ViewDimension = D3D11_VPOV_DIMENSION_TEXTURE2D;
                view_desc.Anonymous.Texture2D = D3D11_TEX2D_VPOV { MipSlice: 0 };
                let mut view: Option<ID3D11VideoProcessorOutputView> = None;
                self.video_device
                    .0
                    .CreateVideoProcessorOutputView(&resource, &processor.0.enumerator, &view_desc, Some(&mut view))
                    .map_err(fail("创建视频输出视图"))?;
                view
            } else {
                None
            };
            let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, &texture, 0, false)
                .map_err(fail("把纹理包成 DXGI 缓冲"))?;
            let buffer_2d: IMF2DBuffer = buffer.cast().map_err(fail("查询二维缓冲"))?;
            let length = buffer_2d.GetContiguousLength().map_err(fail("读取缓冲长度"))?;
            buffer.SetCurrentLength(length).map_err(fail("设置画面缓冲长度"))?;
            let base_buf_refs = com_ref_count(&buffer);
            let base_tex_refs = com_ref_count(&texture);
            Ok(SampleTarget { buffer, texture, output_view, base_buf_refs, base_tex_refs })
        }
    }

    /// 把采集到的 BGRA 纹理拷进样本输出纹理（同尺寸 BGRA 直拷，其余走视频处理器转 NV12 或缩放）。
    pub fn copy_frame(&mut self, target: &SampleTarget, source: &ID3D11Texture2D) -> Result<()> {
        unsafe {
            let mut src_desc: D3D11_TEXTURE2D_DESC = std::mem::zeroed();
            source.GetDesc(&mut src_desc);
            let clamped = clamp_source_rect(self.source_rect, src_desc.Width, src_desc.Height)
                .ok_or_else(|| Error::message("拷贝画面", "源纹理尺寸异常"))?;
            let left = clamped.left;
            let top = clamped.top;
            let right = clamped.right;
            let bottom = clamped.bottom;
            let rect_w = (right - left) as u32;
            let rect_h = (bottom - top) as u32;
            let src_resource: ID3D11Resource = source.cast().map_err(fail("转换源纹理"))?;
            let dst_resource: ID3D11Resource = target.texture.cast().map_err(fail("转换目标纹理"))?;

            if !self.nv12 && rect_w == self.width && rect_h == self.height {
                let region = D3D11_BOX {
                    left: left as u32,
                    top: top as u32,
                    front: 0,
                    right: right as u32,
                    bottom: bottom as u32,
                    back: 1,
                };
                self.context.0.CopySubresourceRegion(
                    &dst_resource,
                    0,
                    0,
                    0,
                    0,
                    &src_resource,
                    0,
                    Some(&region),
                );
            } else {
                let Some(processor) = self.processor.as_ref() else {
                    return Err(Error::message("拷贝画面", "缺少视频处理器"));
                };
                let Some(output_view) = target.output_view.as_ref() else {
                    return Err(Error::message("拷贝画面", "缺少视频输出视图"));
                };
                let mut view_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC::default();
                view_desc.ViewDimension = D3D11_VPIV_DIMENSION_TEXTURE2D;
                view_desc.Anonymous.Texture2D = D3D11_TEX2D_VPIV { MipSlice: 0, ArraySlice: 0 };
                let mut input_view: Option<ID3D11VideoProcessorInputView> = None;
                self.video_device
                    .0
                    .CreateVideoProcessorInputView(
                        &src_resource,
                        &processor.0.enumerator,
                        &view_desc,
                        Some(&mut input_view),
                    )
                    .map_err(fail("创建视频输入视图"))?;
                let Some(input_view) = input_view else {
                    return Err(Error::message("创建视频输入视图", "返回空视图"));
                };
                if self.last_processor_rect != Some(clamped) {
                    processor_ctx(
                        &self.video_context.0,
                        &processor.0.processor,
                        Some(clamped),
                        self.width,
                        self.height,
                        self.nv12,
                    );
                    self.last_processor_rect = Some(clamped);
                }
                let mut stream = D3D11_VIDEO_PROCESSOR_STREAM::default();
                stream.Enable = BOOL(1);
                stream.OutputIndex = 0;
                stream.InputFrameOrField = 0;
                stream.pInputSurface = std::mem::ManuallyDrop::new(Some(input_view));

                // 可选 Stream 1：把摄像头画中画在同一次 VideoProcessorBlt 内烧录进成片。
                let mut cam_stream_opt: Option<D3D11_VIDEO_PROCESSOR_STREAM> = None;
                if let Some(cam) = self.camera_pip.as_mut() {
                    if cam.supported {
                        if let Ok(guard) = cam.feed.lock() {
                            if guard.seq != cam.last_seq
                                && guard.width > 0
                                && guard.height > 0
                                && guard.pixels.len() == (guard.width as usize) * (guard.height as usize)
                            {
                                let need_tex = cam.texture.is_none()
                                    || cam.tex_w != guard.width
                                    || cam.tex_h != guard.height;
                                if need_tex {
                                    let desc = D3D11_TEXTURE2D_DESC {
                                        Width: guard.width,
                                        Height: guard.height,
                                        MipLevels: 1,
                                        ArraySize: 1,
                                        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                                        Usage: D3D11_USAGE_DEFAULT,
                                        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                                        CPUAccessFlags: 0,
                                        MiscFlags: 0,
                                    };
                                    let mut tex: Option<ID3D11Texture2D> = None;
                                    if self.device.0.CreateTexture2D(&desc, None, Some(&mut tex)).is_ok() {
                                        if let Some(t) = tex {
                                            if let Ok(res) = t.cast::<ID3D11Resource>() {
                                                let mut iv: Option<ID3D11VideoProcessorInputView> = None;
                                                if self
                                                    .video_device
                                                    .0
                                                    .CreateVideoProcessorInputView(
                                                        &res,
                                                        &processor.0.enumerator,
                                                        &view_desc,
                                                        Some(&mut iv),
                                                    )
                                                    .is_ok()
                                                {
                                                    cam.input_view = iv.map(Threaded);
                                                    cam.texture = Some(Threaded(t));
                                                    cam.tex_w = guard.width;
                                                    cam.tex_h = guard.height;
                                                }
                                            }
                                        }
                                    }
                                }
                                if let Some(t) = cam.texture.as_ref() {
                                    if let Ok(res) = t.0.cast::<ID3D11Resource>() {
                                        self.context.0.UpdateSubresource(
                                            &res,
                                            0,
                                            None,
                                            guard.pixels.as_ptr() as *const c_void,
                                            guard.width * 4,
                                            0,
                                        );
                                        cam.last_seq = guard.seq;
                                    }
                                }
                            }
                        }
                        if let Some(iv) = cam.input_view.as_ref() {
                            if let Some(layout) = recframe_core::camera_pip::camera_pip_layout(
                                self.width,
                                self.height,
                                cam.tex_w,
                                cam.tex_h,
                                &cam.settings,
                            ) {
                                let cam_src = RECT {
                                    left: 0,
                                    top: 0,
                                    right: cam.tex_w as i32,
                                    bottom: cam.tex_h as i32,
                                };
                                let cam_dst = RECT {
                                    left: layout.x as i32,
                                    top: layout.y as i32,
                                    right: (layout.x + layout.w) as i32,
                                    bottom: (layout.y + layout.h) as i32,
                                };
                                let cam_cs = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 2 << 4 };
                                self.video_context.0.VideoProcessorSetStreamSourceRect(&processor.0.processor, 1, true, Some(&cam_src));
                                self.video_context.0.VideoProcessorSetStreamDestRect(&processor.0.processor, 1, true, Some(&cam_dst));
                                self.video_context.0.VideoProcessorSetStreamColorSpace(&processor.0.processor, 1, &cam_cs);
                                self.video_context.0.VideoProcessorSetStreamAutoProcessingMode(&processor.0.processor, 1, false);
                                let mut s1 = D3D11_VIDEO_PROCESSOR_STREAM::default();
                                s1.Enable = BOOL(1);
                                s1.OutputIndex = 0;
                                s1.InputFrameOrField = 0;
                                s1.pInputSurface = std::mem::ManuallyDrop::new(Some(iv.0.clone()));
                                cam_stream_opt = Some(s1);
                            }
                        }
                    }
                }

                let result = if let Some(s1) = cam_stream_opt.as_mut() {
                    let pair = [
                        std::ptr::read(&stream),
                        std::ptr::read(s1),
                    ];
                    let res = self
                        .video_context
                        .0
                        .VideoProcessorBlt(&processor.0.processor, output_view, 0, &pair)
                        .map_err(fail("合成画面与摄像头"));
                    std::mem::forget(pair);
                    res
                } else {
                    self.video_context
                        .0
                        .VideoProcessorBlt(&processor.0.processor, output_view, 0, std::slice::from_ref(&stream))
                        .map_err(fail("处理画面"))
                };
                if let Some(s1) = cam_stream_opt.as_mut() {
                    std::mem::ManuallyDrop::drop(&mut s1.pInputSurface);
                }
                std::mem::ManuallyDrop::drop(&mut stream.pInputSurface);
                result?;
            }

            // 缓存最近一帧已转换好的目标纹理，供静止补帧直接显存拷贝。
            if self.cached_output.is_none() {
                if let Ok(tex) = self.create_output_texture() {
                    self.cached_output = Some(Threaded(tex));
                }
            }
            if let Some(cached) = self.cached_output.as_ref() {
                let cached_res: ID3D11Resource = cached.0.cast().map_err(fail("转换缓存纹理"))?;
                self.context.0.CopyResource(&cached_res, &dst_resource);
            }
        }
        Ok(())
    }

    /// 静止补帧直接把上一张已转换的输出纹理显存直拷进目标槽位，跳过颜色转换。
    pub fn copy_cached(&self, target: &SampleTarget) -> Result<bool> {
        let Some(cached) = self.cached_output.as_ref() else {
            return Ok(false);
        };
        unsafe {
            let cached_res: ID3D11Resource = cached.0.cast().map_err(fail("转换缓存纹理"))?;
            let dst_res: ID3D11Resource = target.texture.cast().map_err(fail("转换目标纹理"))?;
            self.context.0.CopyResource(&dst_res, &cached_res);
        }
        Ok(true)
    }
}

unsafe fn processor_ctx(
    context: &ID3D11VideoContext,
    processor: &ID3D11VideoProcessor,
    source: Option<RECT>,
    width: u32,
    height: u32,
    nv12: bool,
) {
    let dest = RECT { left: 0, top: 0, right: width as i32, bottom: height as i32 };
    context.VideoProcessorSetStreamSourceRect(processor, 0, source.is_some(), source.as_ref().map(|r| r as *const RECT));
    context.VideoProcessorSetStreamDestRect(processor, 0, true, Some(&dest as *const RECT));
    context.VideoProcessorSetOutputTargetRect(processor, true, Some(&dest as *const RECT));
    if nv12 {
        // 输入为桌面 RGB 全范围（0-255），输出为 BT.709 电视范围（16-235）。
        let stream_cs = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 2 << 4 };
        let output_cs = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: (1 << 2) | (1 << 4) };
        context.VideoProcessorSetStreamColorSpace(processor, 0, &stream_cs);
        context.VideoProcessorSetOutputColorSpace(processor, &output_cs);
    }
    // 禁用 GPU 驱动针对影视内容自动开启的降噪、边缘平滑与动态对比度处理，保持桌面文字锐利。
    context.VideoProcessorSetStreamAutoProcessingMode(processor, 0, false);
}

pub fn create_item_for_monitor_compat(monitor: HMONITOR) -> Result<GraphicsCaptureItem> {
    capture_item_for_monitor(monitor)
}

pub struct CaptureSession {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    token: i64,
}

impl CaptureSession {
    pub fn start(
        device: &GraphicsDevice,
        item: &GraphicsCaptureItem,
        frame_width: u32,
        frame_height: u32,
        record_cursor: bool,
        sink: Arc<FrameSink>,
    ) -> Result<Self> {
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device.winrt,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            POOL_BUFFERS,
            SizeInt32 { Width: frame_width as i32, Height: frame_height as i32 },
        )
        .map_err(fail("创建帧池"))?;
        let session = pool.CreateCaptureSession(item).map_err(fail("创建采集会话"))?;
        let _ = session.SetIsCursorCaptureEnabled(record_cursor);
        if let Err(err) = session.SetIsBorderRequired(false) {
            log::info(format!("关闭录制边框失败，系统可能不支持：{err}"));
        }

        let callback_pool = pool.clone();
        let handler = TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |_, _| {
            sink.on_frames(&callback_pool);
            Ok(())
        });
        let token = match pool.FrameArrived(&handler) {
            Ok(token) => token,
            Err(err) => {
                let _ = session.Close();
                let _ = pool.Close();
                return Err(crate::win::win_error("注册帧回调", err));
            }
        };
        if let Err(err) = session.StartCapture() {
            let _ = pool.RemoveFrameArrived(token);
            let _ = session.Close();
            let _ = pool.Close();
            return Err(crate::win::win_error("开始采集", err));
        }
        Ok(Self { pool, session, token })
    }

    pub fn stop(self) {
        let _ = self.pool.RemoveFrameArrived(self.token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

/// 精确有理数 CFR 时间轴计算（避免 `10_000_000 / 60 = 166_666` 截断漂移）。
#[derive(Clone, Copy, Debug)]
pub(crate) struct FrameClock {
    fps: u32,
    qpc_freq: i64,
}

impl FrameClock {
    pub(crate) fn new(fps: u32, qpc_freq: i64) -> Self {
        Self { fps: fps.max(1), qpc_freq: qpc_freq.max(1) }
    }

    pub(crate) fn pts_100ns(&self, index: u64) -> i64 {
        ((index as u128 * 10_000_000) / self.fps as u128) as i64
    }

    pub(crate) fn duration_100ns(&self, index: u64) -> i64 {
        (self.pts_100ns(index + 1) - self.pts_100ns(index)).max(1)
    }

    pub(crate) fn slot_qpc(&self) -> i64 {
        (self.qpc_freq / self.fps as i64).max(1)
    }

    pub(crate) fn deadline_qpc(&self, start_qpc: i64, paused_qpc: i64, index: u64) -> i64 {
        start_qpc + paused_qpc + ((index as i128 * self.qpc_freq as i128) / self.fps as i128) as i64
    }
}

struct HighResTimer(isize);

impl HighResTimer {
    fn new() -> Option<Self> {
        unsafe {
            let h = CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
            .or_else(|_| CreateWaitableTimerExW(None, PCWSTR::null(), 0, TIMER_ALL_ACCESS.0))
            .ok()?;
            Some(Self(h.0 as isize))
        }
    }

    fn sleep_until_qpc(&self, target_qpc: i64, qpc_freq: i64) {
        let remain_qpc = target_qpc - qpc_now();
        if remain_qpc <= 0 {
            return;
        }
        let remain_100ns = (remain_qpc as i128 * 10_000_000 / qpc_freq.max(1) as i128) as i64;
        if remain_100ns > 1_500 {
            let due = -(remain_100ns - 1_000).max(1);
            unsafe {
                let h = HANDLE(self.0 as *mut c_void);
                if SetWaitableTimer(h, &due, 0, None, None, false).is_ok() {
                    let _ = WaitForSingleObject(h, 200);
                }
            }
        }
        while qpc_now() < target_qpc {
            std::hint::spin_loop();
        }
    }
}

impl Drop for HighResTimer {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(HANDLE(self.0 as *mut c_void));
        }
    }
}

struct AtomicCounters {
    frames: AtomicU64,
    dropped: AtomicU64,
    errors: AtomicU64,
    duplicated: AtomicU64,
}

impl AtomicCounters {
    fn new() -> Self {
        Self {
            frames: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
            errors: AtomicU64::new(0),
            duplicated: AtomicU64::new(0),
        }
    }

    fn snapshot(&self) -> FrameCounters {
        FrameCounters {
            frames: self.frames.load(Ordering::Relaxed),
            dropped: self.dropped.load(Ordering::Relaxed),
            errors: self.errors.load(Ordering::Relaxed),
            duplicated: self.duplicated.load(Ordering::Relaxed),
        }
    }
}

struct LatestFrame {
    seq: u64,
    arrival_qpc: i64,
    texture: Option<Threaded<ID3D11Texture2D>>,
    width: u32,
    height: u32,
    format: DXGI_FORMAT,
}

impl LatestFrame {
    fn empty() -> Self {
        Self {
            seq: 0,
            arrival_qpc: 0,
            texture: None,
            width: 0,
            height: 0,
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
        }
    }
}

pub struct FrameSink {
    device: Threaded<ID3D11Device>,
    context: Threaded<ID3D11DeviceContext>,
    latest: Arc<Mutex<LatestFrame>>,
    cv: Arc<Condvar>,
    paused: Arc<AtomicBool>,
    closed: Arc<AtomicBool>,
    counters: Arc<AtomicCounters>,
    pacer: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl FrameSink {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: ID3D11Device,
        context: ID3D11DeviceContext,
        source: SampleSource,
        sender: Sender<Msg>,
        in_flight: Arc<AtomicUsize>,
        max_in_flight: usize,
        paused: Arc<AtomicBool>,
        fps: u32,
    ) -> Arc<Self> {
        let closed = Arc::new(AtomicBool::new(false));
        let latest = Arc::new(Mutex::new(LatestFrame::empty()));
        let cv = Arc::new(Condvar::new());
        let counters = Arc::new(AtomicCounters::new());

        let sink = Arc::new(Self {
            device: Threaded(device),
            context: Threaded(context),
            latest: latest.clone(),
            cv: cv.clone(),
            paused: paused.clone(),
            closed: closed.clone(),
            counters: counters.clone(),
            pacer: Mutex::new(None),
        });

        let pacer_latest = latest;
        let pacer_cv = cv;
        let pacer_paused = paused;
        let pacer_closed = closed;
        let pacer_counters = counters;

        if let Ok(handle) = std::thread::Builder::new().name("recframe-pacer".to_string()).spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            run_pacer(
                source,
                sender,
                in_flight,
                max_in_flight,
                pacer_latest,
                pacer_cv,
                pacer_paused,
                pacer_closed,
                pacer_counters,
                fps,
            );
            unsafe { CoUninitialize() };
        }) {
            if let Ok(mut guard) = sink.pacer.lock() {
                *guard = Some(handle);
            }
        }
        sink
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
        self.cv.notify_all();
        if let Ok(mut guard) = self.pacer.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }

    pub fn counters(&self) -> FrameCounters {
        self.counters.snapshot()
    }

    fn record_error(&self, context: &str, detail: &str) {
        let n = self.counters.errors.fetch_add(1, Ordering::Relaxed) + 1;
        if n <= 5 {
            log::error(format!("{context}：{detail}"));
        }
    }

    /// WGC 回调只保留队列中最新一帧并拷入常驻暂存纹理，不在 240Hz 下执行颜色转换或向编码器发帧。
    fn on_frames(&self, pool: &Direct3D11CaptureFramePool) {
        let mut newest: Option<Direct3D11CaptureFrame> = None;
        while let Ok(frame) = pool.TryGetNextFrame() {
            newest = Some(frame);
        }
        let Some(frame) = newest else { return };
        if self.paused.load(Ordering::Relaxed) || self.closed.load(Ordering::Relaxed) {
            return;
        }
        let surface = match frame.Surface() {
            Ok(s) => s,
            Err(err) => {
                self.record_error("读取帧表面失败", &err.to_string());
                return;
            }
        };
        let access: IDirect3DDxgiInterfaceAccess = match surface.cast() {
            Ok(a) => a,
            Err(err) => {
                self.record_error("读取帧表面失败", &err.to_string());
                return;
            }
        };
        let src_tex: ID3D11Texture2D = match unsafe { access.GetInterface() } {
            Ok(t) => t,
            Err(err) => {
                self.record_error("读取帧纹理失败", &err.to_string());
                return;
            }
        };
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { src_tex.GetDesc(&mut desc) };
        let arrival = qpc_now();

        let Ok(mut latest) = self.latest.lock() else { return };
        let need_alloc = latest.texture.is_none()
            || latest.width != desc.Width
            || latest.height != desc.Height
            || latest.format != desc.Format;
        if need_alloc {
            let mut staging_desc = desc;
            staging_desc.Usage = D3D11_USAGE_DEFAULT;
            // D3D11 CreateVideoProcessorInputView 要求输入纹理支持 RENDER_TARGET（或与源纹理一致），仅设 SHADER_RESOURCE 会返回 E_INVALIDARG。
            staging_desc.BindFlags = (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32;
            staging_desc.CPUAccessFlags = 0;
            staging_desc.MiscFlags = 0;
            staging_desc.MipLevels = 1;
            staging_desc.ArraySize = 1;
            let mut created: Option<ID3D11Texture2D> = None;
            if let Err(err) = unsafe { self.device.0.CreateTexture2D(&staging_desc, None, Some(&mut created)) } {
                drop(latest);
                self.record_error("创建暂存帧纹理失败", &err.to_string());
                return;
            }
            latest.texture = created.map(Threaded);
            latest.width = desc.Width;
            latest.height = desc.Height;
            latest.format = desc.Format;
        }
        if let Some(dst) = latest.texture.as_ref() {
            let copy_res = unsafe {
                let src_res: Result<ID3D11Resource> = src_tex.cast().map_err(fail("转换源帧纹理"));
                let dst_res: Result<ID3D11Resource> = dst.0.cast().map_err(fail("转换暂存纹理"));
                match (src_res, dst_res) {
                    (Ok(sr), Ok(dr)) => {
                        self.context.0.CopyResource(&dr, &sr);
                        Ok(())
                    }
                    (Err(e), _) | (_, Err(e)) => Err(e),
                }
            };
            if let Err(err) = copy_res {
                drop(latest);
                self.record_error("拷贝最新帧失败", &err.to_string());
                return;
            }
            latest.seq = latest.seq.wrapping_add(1);
            latest.arrival_qpc = arrival;
            self.cv.notify_one();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_pacer(
    mut source: SampleSource,
    sender: Sender<Msg>,
    in_flight: Arc<AtomicUsize>,
    max_in_flight: usize,
    latest: Arc<Mutex<LatestFrame>>,
    cv: Arc<Condvar>,
    paused: Arc<AtomicBool>,
    closed: Arc<AtomicBool>,
    counters: Arc<AtomicCounters>,
    fps: u32,
) {
    let qpc_freq = qpc_frequency().max(1);
    let clock = FrameClock::new(fps, qpc_freq);
    let slot_qpc = clock.slot_qpc();
    let timer = HighResTimer::new();

    // 等待第一帧真正到来后再建立时间零点，避免首部全黑或空等。
    let first_ok = {
        let Ok(mut guard) = latest.lock() else { return };
        while guard.seq == 0 && !closed.load(Ordering::Relaxed) {
            let Ok((g, _)) = cv.wait_timeout(guard, Duration::from_millis(20)) else {
                return;
            };
            guard = g;
        }
        guard.seq > 0 && !closed.load(Ordering::Relaxed)
    };
    if !first_ok {
        return;
    }

    let start_qpc = qpc_now();
    let origin_100ns = qpc_to_100ns(start_qpc);
    let mut paused_qpc = 0i64;
    let mut frame_index = 0u64;
    let mut last_encoded_seq = 0u64;
    let mut catchup_streak = 0u32;

    while !closed.load(Ordering::Relaxed) {
        if paused.load(Ordering::Relaxed) {
            let pause_start = qpc_now();
            while paused.load(Ordering::Relaxed) && !closed.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(8));
            }
            paused_qpc += (qpc_now() - pause_start).max(0);
            catchup_streak = 0;
            continue;
        }

        if frame_index > 0 {
            let deadline = clock.deadline_qpc(start_qpc, paused_qpc, frame_index);
            let now = qpc_now();
            if now < deadline {
                if let Some(t) = timer.as_ref() {
                    t.sleep_until_qpc(deadline, qpc_freq);
                } else {
                    let rem_ns = ((deadline - now) as i128 * 1_000_000_000 / qpc_freq as i128).max(0) as u64;
                    if rem_ns > 1_500_000 {
                        std::thread::sleep(Duration::from_nanos(rem_ns - 1_000_000));
                    }
                    while qpc_now() < deadline && !closed.load(Ordering::Relaxed) {
                        std::hint::spin_loop();
                    }
                }
                catchup_streak = 0;
            } else {
                catchup_streak = catchup_streak.saturating_add(1);
            }
            if closed.load(Ordering::Relaxed) || paused.load(Ordering::Relaxed) {
                continue;
            }

            // 60Hz 边界相位宽容：画面处于活跃更新期且新帧尚未到达时微等最多 2ms，防止「重复+丢帧」。
            let (seq_now, arrival_now) = match latest.lock() {
                Ok(g) => (g.seq, g.arrival_qpc),
                Err(_) => break,
            };
            if seq_now == last_encoded_seq && catchup_streak <= 1 {
                let now2 = qpc_now();
                if now2.saturating_sub(arrival_now) < slot_qpc.saturating_mul(2) {
                    if let Ok(guard) = latest.lock() {
                        let _ = cv.wait_timeout_while(guard, Duration::from_micros(PHASE_GRACE_US), |st| {
                            st.seq == last_encoded_seq && !closed.load(Ordering::Relaxed) && !paused.load(Ordering::Relaxed)
                        });
                    }
                }
            }
        }

        if closed.load(Ordering::Relaxed) || paused.load(Ordering::Relaxed) {
            continue;
        }

        let pts = clock.pts_100ns(frame_index);
        let duration = clock.duration_100ns(frame_index);

        if in_flight.load(Ordering::Relaxed) >= max_in_flight {
            counters.dropped.fetch_add(1, Ordering::Relaxed);
            frame_index += 1;
            continue;
        }
        let slot_buf = match source.acquire() {
            Ok(slot) => slot,
            Err(_) => {
                counters.dropped.fetch_add(1, Ordering::Relaxed);
                frame_index += 1;
                continue;
            }
        };

        let emit_res = {
            let cam_updated = source.has_new_camera_frame();
            let Ok(guard) = latest.lock() else { break };
            if guard.seq != last_encoded_seq || cam_updated {
                if let Some(tex) = guard.texture.as_ref() {
                    let res = source.copy_frame(slot_buf.target(), &tex.0);
                    let next_seq = guard.seq;
                    drop(guard);
                    res.map(|()| (true, next_seq))
                } else {
                    drop(guard);
                    source.copy_cached(slot_buf.target()).map(|_| (false, last_encoded_seq))
                }
            } else {
                let tex_fallback = guard.texture.as_ref().map(|t| t.0.clone());
                drop(guard);
                match source.copy_cached(slot_buf.target()) {
                    Ok(true) => Ok((false, last_encoded_seq)),
                    Ok(false) => {
                        if let Some(tex) = tex_fallback {
                            source.copy_frame(slot_buf.target(), &tex).map(|()| (false, last_encoded_seq))
                        } else {
                            Ok((false, last_encoded_seq))
                        }
                    }
                    Err(e) => Err(e),
                }
            }
        };

        match emit_res {
            Ok((is_fresh, next_seq)) => {
                in_flight.fetch_add(1, Ordering::Relaxed);
                if sender.send(Msg::Video(Threaded(slot_buf), origin_100ns, pts, duration)).is_err() {
                    in_flight.fetch_sub(1, Ordering::Relaxed);
                    counters.dropped.fetch_add(1, Ordering::Relaxed);
                    break;
                }
                if is_fresh {
                    last_encoded_seq = next_seq;
                    counters.frames.fetch_add(1, Ordering::Relaxed);
                } else {
                    counters.duplicated.fetch_add(1, Ordering::Relaxed);
                }
            }
            Err(err) => {
                let n = counters.errors.fetch_add(1, Ordering::Relaxed) + 1;
                if n <= 5 {
                    log::error(format!("处理画面帧失败：{err}"));
                }
            }
        }

        frame_index += 1;

        // 单轮最多连续补追 2 帧，若遇长时间系统挂起则稍作让步避免雪崩占用 GPU。
        if catchup_streak >= MAX_CATCHUP_PER_TICK {
            let next_deadline = clock.deadline_qpc(start_qpc, paused_qpc, frame_index);
            if qpc_now() >= next_deadline {
                catchup_streak = 0;
                std::thread::yield_now();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_source_rect_handles_shrink_and_bounds() {
        assert_eq!(clamp_source_rect(RECT { left: 10, top: 20, right: 200, bottom: 120 }, 1920, 1080), Some(RECT { left: 10, top: 20, right: 200, bottom: 120 }));
        assert_eq!(clamp_source_rect(RECT { left: 500, top: 500, right: 800, bottom: 700 }, 200, 100), Some(RECT { left: 199, top: 99, right: 200, bottom: 100 }));
        assert_eq!(clamp_source_rect(RECT { left: -10, top: -5, right: 0, bottom: 0 }, 100, 100), Some(RECT { left: 0, top: 0, right: 1, bottom: 1 }));
        assert_eq!(clamp_source_rect(RECT { left: 0, top: 0, right: 1, bottom: 1 }, 1, 100), None);
    }

    #[test]
    fn frame_clock_exact_cfr_60_30_120() {
        for fps in [30u32, 60u32, 120u32] {
            let clock = FrameClock::new(fps, 10_000_000);
            let mut sum_dur = 0i64;
            for i in 0..fps as u64 {
                let d = clock.duration_100ns(i);
                let ideal = 10_000_000i64 / fps as i64;
                assert!((d - ideal).abs() <= 1, "fps={fps} i={i} d={d} ideal={ideal}");
                assert_eq!(clock.pts_100ns(i + 1) - clock.pts_100ns(i), d);
                sum_dur += d;
            }
            assert_eq!(sum_dur, 10_000_000, "fps={fps} 1 秒总时长必须精确等于 10_000_000");
        }
    }

    #[test]
    fn frame_clock_60fps_no_irregular_dts_over_ten_seconds() {
        let clock = FrameClock::new(60, 10_000_000);
        let total = 600u64;
        for i in 0..total {
            let dt = clock.pts_100ns(i + 1) - clock.pts_100ns(i);
            assert!(
                (166_666..=166_667).contains(&dt),
                "frame {i} dt={dt} 偏离 16.667ms"
            );
            // 模拟 MP4 timescale=60000 下的量化间隔必须恒为 1000 tick。
            let t0 = ((clock.pts_100ns(i) as i128 * 60_000 + 5_000_000) / 10_000_000) as i64;
            let t1 = ((clock.pts_100ns(i + 1) as i128 * 60_000 + 5_000_000) / 10_000_000) as i64;
            assert_eq!(t1 - t0, 1000, "frame {i} 60kHz timescale tick 间隔={}", t1 - t0);
        }
    }

    #[test]
    fn frame_clock_pause_resume_preserves_grid() {
        let freq = 10_000_000i64;
        let clock = FrameClock::new(60, freq);
        let start = 50_000_000i64;
        let d10 = clock.deadline_qpc(start, 0, 10);
        let pause_len = 50_000_000i64; // 暂停 5 秒
        let d11 = clock.deadline_qpc(start, pause_len, 11);
        assert_eq!(d11 - d10 - pause_len, clock.deadline_qpc(start, 0, 11) - d10);
        assert_eq!(clock.pts_100ns(11) - clock.pts_100ns(10), clock.duration_100ns(10));
    }
}
