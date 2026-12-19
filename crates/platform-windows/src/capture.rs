//! 显卡设备、Windows Graphics Capture 采集、GPU 色彩转换（BGRA → NV12）、缩放与纹理池复用。
//!
//! 帧回调在 WGC 的线程池线程上执行：从固定大小的纹理池取槽位，通过 D3D11 视频处理器
//! 完成裁剪/缩放并直接输出 NV12，再交给写入线程。静止补帧直接复用上一张已转换的纹理。

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use recframe_core::error::{Error, Result};
use recframe_core::log;
use windows::core::{factory, IInspectable, Interface, BOOL};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11_TEX2D_VPIV, D3D11_TEX2D_VPOV, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, D3D11_VIDEO_PROCESSOR_COLOR_SPACE,
    D3D11_VIDEO_PROCESSOR_CONTENT_DESC, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_STREAM,
    D3D11_VPIV_DIMENSION_TEXTURE2D, D3D11_VPOV_DIMENSION_TEXTURE2D, ID3D11Device, ID3D11DeviceContext,
    D3D11_VIDEO_USAGE_OPTIMAL_QUALITY, ID3D11Multithread, ID3D11Resource, ID3D11Texture2D, ID3D11VideoContext,
    ID3D11VideoDevice, ID3D11VideoProcessor, ID3D11VideoProcessorEnumerator, ID3D11VideoProcessorInputView,
    ID3D11VideoProcessorOutputView,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_RATIONAL, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

use crate::recorder::Msg;
use crate::targets::{ResolvedTarget, TargetKind};
use crate::win::{fail, qpc_now, qpc_to_100ns, Threaded};

/// 帧时间和到达时间相差超过这个值（100 纳秒），就改用到达时间。
const CLOCK_TOLERANCE: i64 = 200_000_000;
/// 帧池缓冲数（双缓冲降低常驻共享显存）。
const POOL_BUFFERS: i32 = 2;
/// 样本纹理池固定容量，高于写入通道深度以适配异步硬件编码器。
const POOL_SLOTS: usize = 18;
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

/// 给帧回调用的样本来源：维护固定容量的纹理池，支持 GPU BGRA → NV12 转换与裁剪缩放。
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
                let result = self
                    .video_context
                    .0
                    .VideoProcessorBlt(&processor.0.processor, output_view, 0, std::slice::from_ref(&stream))
                    .map_err(fail("处理画面"));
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

pub struct FrameSink {
    inner: Mutex<FrameSinkInner>,
    closed: Arc<AtomicBool>,
    ticker: Mutex<Option<std::thread::JoinHandle<()>>>,
}

struct FrameSinkInner {
    source: SampleSource,
    sender: Sender<Msg>,
    in_flight: Arc<AtomicUsize>,
    max_in_flight: usize,
    paused: Arc<AtomicBool>,
    use_arrival_time: bool,
    checked_clock: bool,
    counters: FrameCounters,
    min_interval: i64,
    /// CFR 时间网格的起点（第一帧的真实时间）。
    base_time: Option<i64>,
    /// 已写出的最后一帧 PTS，以及那帧对应的真实时间，用来判断是卡壳还是暂停。
    last_time: Option<i64>,
    last_real: Option<i64>,
    last_texture: Option<ID3D11Texture2D>,
}

impl FrameSink {
    pub fn new(
        _context: ID3D11DeviceContext,
        source: SampleSource,
        sender: Sender<Msg>,
        in_flight: Arc<AtomicUsize>,
        max_in_flight: usize,
        paused: Arc<AtomicBool>,
        fps: u32,
    ) -> Arc<Self> {
        let closed = Arc::new(AtomicBool::new(false));
        let min_interval = 10_000_000 / fps.max(1) as i64;
        let sleep_ms = ((min_interval / 40_000) as u64).clamp(1, 6);
        let sink = Arc::new(Self {
            inner: Mutex::new(FrameSinkInner {
                source,
                sender,
                in_flight,
                max_in_flight,
                paused,
                use_arrival_time: false,
                checked_clock: false,
                counters: FrameCounters::default(),
                min_interval,
                base_time: None,
                last_time: None,
                last_real: None,
                last_texture: None,
            }),
            closed: closed.clone(),
            ticker: Mutex::new(None),
        });
        let weak = Arc::downgrade(&sink);
        if let Ok(handle) = std::thread::Builder::new().name("recframe-ticker".to_string()).spawn(move || {
            while !closed.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(sleep_ms));
                if closed.load(Ordering::Relaxed) {
                    break;
                }
                let Some(sink) = weak.upgrade() else { break };
                let locked = sink.inner.lock();
                if let Ok(mut inner) = locked {
                    if let Err(err) = inner.fill_gap() {
                        inner.counters.errors += 1;
                        if inner.counters.errors <= 5 {
                            log::error(format!("补帧失败：{err}"));
                        }
                    }
                }
            }
        }) {
            if let Ok(mut guard) = sink.ticker.lock() {
                *guard = Some(handle);
            }
        }
        sink
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
        if let Ok(mut guard) = self.ticker.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }

    pub fn counters(&self) -> FrameCounters {
        match self.inner.lock() {
            Ok(inner) => inner.counters,
            Err(_) => FrameCounters::default(),
        }
    }

    fn on_frames(&self, pool: &Direct3D11CaptureFramePool) {
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        while let Ok(frame) = pool.TryGetNextFrame() {
            if let Err(err) = inner.push(&frame) {
                inner.counters.errors += 1;
                if inner.counters.errors <= 5 {
                    log::error(format!("处理画面帧失败：{err}"));
                }
            }
        }
    }
}

impl FrameSinkInner {
    fn push(&mut self, frame: &Direct3D11CaptureFrame) -> Result<()> {
        let arrival = qpc_to_100ns(qpc_now());
        let presented = frame.SystemRelativeTime().map_err(fail("读取帧时间"))?.duration;
        if !self.checked_clock {
            self.checked_clock = true;
            let drift = (presented - arrival).abs();
            if drift > CLOCK_TOLERANCE {
                self.use_arrival_time = true;
                log::error(format!("帧时间与本机时钟相差 {drift}（100 纳秒），改用到达时间"));
            } else {
                log::info(format!("帧时间与本机时钟相差 {drift}（100 纳秒），使用帧时间"));
            }
        }
        let time = if self.use_arrival_time { arrival } else { presented };
        if self.paused.load(Ordering::Relaxed) {
            return Ok(());
        }
        // 恒定帧率（CFR）：PTS 固定在以首帧为起点的 1/fps 网格上，按最近槽位取整。
        // 同一槽位里的高刷帧直接跳过，不在丢弃前拷纹理；真实时间与 PTS 分开记录，
        // 避免 PTS 越积越落后于墙上时钟、被补帧线程反复插重复帧造成播放抖动。
        let slot = self.min_interval;
        let (pts, accept) = match (self.base_time, self.last_time, self.last_real) {
            (None, _, _) => (time, true),
            (Some(_), Some(last), Some(last_real)) if time - last_real > slot * 4 => {
                // 暂停恢复或长时间没有新画面：重新对齐网格，只往后推一个槽位。
                self.base_time = Some(time);
                (last + slot, true)
            }
            (Some(base), Some(last), _) => {
                let k = ((time - base) as f64 / slot as f64).round() as i64;
                let pts = base + k * slot;
                if pts <= last {
                    (pts, false)
                } else if pts - last > slot * 2 {
                    // 中间缺口交给补帧线程一格一格补，真实帧贴着最后一格写。
                    (last + slot, true)
                } else {
                    (pts, true)
                }
            }
            _ => (time, true),
        };
        if !accept {
            return Ok(());
        }
        let surface = frame.Surface().map_err(fail("读取帧表面"))?;
        let access: IDirect3DDxgiInterfaceAccess = surface.cast().map_err(fail("读取帧表面"))?;
        let texture: ID3D11Texture2D = unsafe { access.GetInterface() }.map_err(fail("读取帧纹理"))?;
        if self.in_flight.load(Ordering::Relaxed) >= self.max_in_flight {
            self.counters.dropped += 1;
            return Ok(());
        }
        let slot_buf = match self.source.acquire() {
            Ok(slot) => slot,
            Err(_) => {
                self.counters.dropped += 1;
                return Ok(());
            }
        };
        self.source.copy_frame(slot_buf.target(), &texture)?;
        self.in_flight.fetch_add(1, Ordering::Relaxed);
        if self.sender.send(Msg::Video(Threaded(slot_buf), pts)).is_err() {
            self.in_flight.fetch_sub(1, Ordering::Relaxed);
            self.counters.dropped += 1;
            return Ok(());
        }
        self.last_texture = Some(texture);
        self.counters.frames += 1;
        self.last_time = Some(pts);
        self.last_real = Some(time);
        Ok(())
    }

    fn fill_gap(&mut self) -> Result<()> {
        if self.paused.load(Ordering::Relaxed) {
            return Ok(());
        }
        let Some(last) = self.last_time else { return Ok(()) };
        let Some(last_real) = self.last_real else { return Ok(()) };
        let Some(texture) = self.last_texture.clone() else { return Ok(()) };
        let wall = qpc_to_100ns(qpc_now());
        let slot = self.min_interval;
        // 补帧只看“离上一帧真实画面过了多久”，不再拿 PTS 和墙上时钟比，避免漂移误判。
        if wall - last_real < slot + slot / 2 {
            return Ok(());
        }
        let time = last + slot;
        if self.in_flight.load(Ordering::Relaxed) >= self.max_in_flight {
            self.counters.dropped += 1;
            return Ok(());
        }
        let slot_buf = match self.source.acquire() {
            Ok(slot) => slot,
            Err(_) => {
                self.counters.dropped += 1;
                return Ok(());
            }
        };
        if !self.source.copy_cached(slot_buf.target())? {
            self.source.copy_frame(slot_buf.target(), &texture)?;
        }
        self.in_flight.fetch_add(1, Ordering::Relaxed);
        if self.sender.send(Msg::Video(Threaded(slot_buf), time)).is_err() {
            self.in_flight.fetch_sub(1, Ordering::Relaxed);
            self.counters.dropped += 1;
            return Ok(());
        }
        self.counters.duplicated += 1;
        self.last_time = Some(time);
        self.last_real = Some(last_real + slot);
        Ok(())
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
}
