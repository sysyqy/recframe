//! 显卡设备、Windows Graphics Capture 采集、区域裁剪与分辨率缩放。
//!
//! 帧回调在 WGC 的线程池线程上执行：把新帧拷进（或缩放拷进）编码器样本，再经通道交给写入线程。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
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
    D3D11CreateDevice, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_TEX2D_VPIV, D3D11_TEX2D_VPOV, D3D11_USAGE_DEFAULT,
    D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, D3D11_VIDEO_PROCESSOR_CONTENT_DESC, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_STREAM,
    D3D11_VIDEO_USAGE_PLAYBACK_NORMAL, D3D11_VPIV_DIMENSION_TEXTURE2D, D3D11_VPOV_DIMENSION_TEXTURE2D, D3D11_BOX,
    ID3D11Device, ID3D11DeviceContext, ID3D11Resource, ID3D11Texture2D, ID3D11VideoContext, ID3D11VideoDevice,
    ID3D11VideoProcessor, ID3D11VideoProcessorEnumerator, ID3D11VideoProcessorInputView,
    ID3D11VideoProcessorOutputView,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_RATIONAL, DXGI_SAMPLE_DESC};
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
/// 帧池缓冲数。
const POOL_BUFFERS: i32 = 4;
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
        let dxgi: IDXGIDevice = d3d.cast().map_err(fail("查询 DXGI 设备"))?;
        let inspectable =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }.map_err(fail("创建 WinRT 图形设备"))?;
        let winrt: IDirect3DDevice = inspectable.cast().map_err(fail("转换 WinRT 图形设备"))?;
        Ok(Self { d3d: Threaded(d3d), context: Threaded(context), winrt })
    }
}

/// 找到接在目标显示器上的显卡。找不到时返回 None，让系统挑默认显卡。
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

/// 采集项的帧尺寸，以及输出尺寸。
pub struct ItemInfo {
    pub item: GraphicsCaptureItem,
    pub frame_width: u32,
    pub frame_height: u32,
    pub source_rect: RECT,
}

/// 按目标创建采集项，并把裁剪框换算到采集项坐标里。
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
        TargetKind::Monitor => RECT { left: 0, top: 0, right: size.Width, bottom: size.Height },
        TargetKind::Window => RECT { left: 0, top: 0, right: size.Width, bottom: size.Height },
        TargetKind::Region => {
            let r = target.source_rect;
            let left = r.left.clamp(0, size.Width);
            let top = r.top.clamp(0, size.Height);
            let right = r.right.clamp(left + 1, size.Width);
            let bottom = r.bottom.clamp(top + 1, size.Height);
            RECT { left, top, right, bottom }
        }
    };
    Ok(ItemInfo { item, frame_width, frame_height, source_rect })
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameCounters {
    pub frames: u64,
    pub dropped: u64,
    pub errors: u64,
    /// 画面没有变化时补出来的重复帧数量。
    pub duplicated: u64,
}

/// 一帧画面的去处：一个带 D3D11 纹理的媒体样本，缩放时还带视频处理器输出视图。
pub struct SampleTarget {
    pub sample: IMFSample,
    pub texture: ID3D11Texture2D,
    pub output_view: Option<ID3D11VideoProcessorOutputView>,
}

struct Processor {
    enumerator: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
}

/// 给帧回调用的样本来源：负责申请输出纹理、裁剪或缩放拷贝。
pub struct SampleSource {
    context: Threaded<ID3D11DeviceContext>,
    device: Threaded<ID3D11Device>,
    video_device: Threaded<ID3D11VideoDevice>,
    video_context: Threaded<ID3D11VideoContext>,
    processor: Option<Threaded<Processor>>,
    pub width: u32,
    pub height: u32,
    pub source_rect: RECT,
}

impl SampleSource {
    /// 建好样本来源。只有输出尺寸和裁剪区域不一样时才创建视频处理器。
    pub fn new(
        device: &GraphicsDevice,
        frame_width: u32,
        frame_height: u32,
        source_rect: RECT,
        output_width: u32,
        output_height: u32,
        fps: u32,
    ) -> Result<Self> {
        let rect_width = (source_rect.right - source_rect.left).max(1) as u32;
        let rect_height = (source_rect.bottom - source_rect.top).max(1) as u32;
        let needs_scaling = rect_width != output_width || rect_height != output_height;
        let mut processor = None;
        if needs_scaling {
            unsafe {
                let video_device: ID3D11VideoDevice =
                    device.d3d.0.cast().map_err(fail("查询 D3D11 视频接口"))?;
                let video_context: ID3D11VideoContext =
                    device.context.0.cast().map_err(fail("查询 D3D11 视频上下文"))?;
                let desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                    InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                    InputFrameRate: DXGI_RATIONAL { Numerator: fps.max(1), Denominator: 1 },
                    InputWidth: frame_width,
                    InputHeight: frame_height,
                    OutputFrameRate: DXGI_RATIONAL { Numerator: fps.max(1), Denominator: 1 },
                    OutputWidth: output_width,
                    OutputHeight: output_height,
                    Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
                };
                let enumerator = video_device
                    .CreateVideoProcessorEnumerator(&desc)
                    .map_err(fail("创建视频处理器枚举"))?;
                let vp = video_device.CreateVideoProcessor(&enumerator, 0).map_err(fail("创建视频处理器"))?;
                processor_ctx(&video_context, &vp, Some(source_rect), output_width, output_height);
                processor = Some(Threaded(Processor { enumerator, processor: vp }));
                log::info(format!(
                    "画面缩放：{}×{} → {}×{}（裁剪 {}×{}）",
                    frame_width, frame_height, output_width, output_height, rect_width, rect_height
                ));
            }
        }
        let video_device: ID3D11VideoDevice =
            device.d3d.0.cast().map_err(fail("查询 D3D11 视频接口"))?;
        let video_context: ID3D11VideoContext =
            device.context.0.cast().map_err(fail("查询 D3D11 视频上下文"))?;
        Ok(Self {
            context: Threaded(device.context.0.clone()),
            device: Threaded(device.d3d.0.clone()),
            video_device: Threaded(video_device),
            video_context: Threaded(video_context),
            processor,
            width: output_width,
            height: output_height,
            source_rect,
        })
    }

    pub fn set_source_rect(&mut self, rect: RECT) -> Result<()> {
        self.source_rect = rect;
        if let Some(processor) = self.processor.as_ref() {
            let needs = {
                let w = (rect.right - rect.left).max(1) as u32;
                let h = (rect.bottom - rect.top).max(1) as u32;
                w != self.width || h != self.height
            };
            if !needs {
                // 裁剪后刚好等于输出尺寸，不再需要缩放；保留处理器但后续直接用拷贝。
            }
            unsafe {
                processor_ctx(&self.video_context.0, &processor.0.processor, Some(rect), self.width, self.height);
            }
        }
        Ok(())
    }

    /// 申请一个空样本：输出纹理 + 媒体样本；需要缩放时同时建好视频处理器输出视图。
    pub fn allocate(&self) -> Result<SampleTarget> {
        unsafe {
            let scaling = self.processor.is_some();
            let desc = D3D11_TEXTURE2D_DESC {
                Width: self.width,
                Height: self.height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: if scaling {
                    (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32
                } else {
                    0
                },
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut texture = None;
            self.device.0.CreateTexture2D(&desc, None, Some(&mut texture)).map_err(fail("创建帧纹理"))?;
            let texture = texture.ok_or_else(|| Error::message("创建帧纹理", "返回空纹理"))?;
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
            // DXGI 表面缓冲默认长度是 0，不填长度时 Sink Writer 写入返回 E_INVALIDARG。
            let buffer_2d: IMF2DBuffer = buffer.cast().map_err(fail("查询二维缓冲"))?;
            let length = buffer_2d.GetContiguousLength().map_err(fail("读取缓冲长度"))?;
            buffer.SetCurrentLength(length).map_err(fail("设置画面缓冲长度"))?;
            let sample = MFCreateSample().map_err(fail("创建画面样本"))?;
            sample.AddBuffer(&buffer).map_err(fail("装填画面样本"))?;
            Ok(SampleTarget { sample, texture, output_view })
        }
    }

    /// 把采集到的纹理拷进样本的输出纹理。尺寸一致就直接拷，不一致就走视频处理器缩放。
    pub fn copy_frame(&self, target: &SampleTarget, source: &ID3D11Texture2D) -> Result<()> {
        unsafe {
            let mut src_desc: D3D11_TEXTURE2D_DESC = std::mem::zeroed();
            source.GetDesc(&mut src_desc);
            let src_w = src_desc.Width;
            let src_h = src_desc.Height;
            let left = self.source_rect.left.clamp(0, src_w as i32);
            let top = self.source_rect.top.clamp(0, src_h as i32);
            let right = self.source_rect.right.clamp(left + 1, src_w as i32);
            let bottom = self.source_rect.bottom.clamp(top + 1, src_h as i32);
            let rect_w = (right - left) as u32;
            let rect_h = (bottom - top) as u32;
            let src_resource: ID3D11Resource = source.cast().map_err(fail("转换源纹理"))?;
            let dst_resource: ID3D11Resource = target.texture.cast().map_err(fail("转换目标纹理"))?;
            if rect_w == self.width && rect_h == self.height {
                // 尺寸一致：直接拷贝整块或裁剪区域。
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
                return Ok(());
            }
            let Some(processor) = self.processor.as_ref() else {
                return Err(Error::message("拷贝画面", "需要缩放但没有视频处理器"));
            };
            let Some(output_view) = target.output_view.as_ref() else {
                return Err(Error::message("拷贝画面", "缩放输出缺少输出视图"));
            };
            let mut view_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC::default();
            view_desc.ViewDimension = D3D11_VPIV_DIMENSION_TEXTURE2D;
            view_desc.Anonymous.Texture2D = D3D11_TEX2D_VPIV { MipSlice: 0, ArraySlice: 0 };
            let mut input_view: Option<ID3D11VideoProcessorInputView> = None;
            self.video_device
                .0
                .CreateVideoProcessorInputView(&src_resource, &processor.0.enumerator, &view_desc, Some(&mut input_view))
                .map_err(fail("创建视频输入视图"))?;
            let Some(input_view) = input_view else {
                return Err(Error::message("创建视频输入视图", "返回空视图"));
            };
            let clamped = RECT { left, top, right, bottom };
            processor_ctx(&self.video_context.0, &processor.0.processor, Some(clamped), self.width, self.height);
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM::default();
            stream.Enable = BOOL(1);
            stream.OutputIndex = 0;
            stream.InputFrameOrField = 0;
            stream.pInputSurface = std::mem::ManuallyDrop::new(Some(input_view));
            let result = self
                .video_context
                .0
                .VideoProcessorBlt(&processor.0.processor, output_view, 0, std::slice::from_ref(&stream))
                .map_err(fail("缩放画面"));
            std::mem::ManuallyDrop::drop(&mut stream.pInputSurface);
            result?;
        }
        Ok(())
    }
}

unsafe fn processor_ctx(
    context: &ID3D11VideoContext,
    processor: &ID3D11VideoProcessor,
    source: Option<RECT>,
    width: u32,
    height: u32,
) {
    let dest = RECT { left: 0, top: 0, right: width as i32, bottom: height as i32 };
    context.VideoProcessorSetStreamSourceRect(processor, 0, source.is_some(), source.as_ref().map(|r| r as *const RECT));
    context.VideoProcessorSetStreamDestRect(processor, 0, true, Some(&dest as *const RECT));
    context.VideoProcessorSetOutputTargetRect(processor, true, Some(&dest as *const RECT));
}

pub fn create_item_for_monitor_compat(monitor: HMONITOR) -> Result<GraphicsCaptureItem> {
    capture_item_for_monitor(monitor)
}

/// 一次采集会话：帧池、采集会话和回调令牌。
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
        let _ = session.SetIsCursorCaptureEnabled(true);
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

    /// 停掉采集。之后不会再有新帧进来。
    pub fn stop(self) {
        let _ = self.pool.RemoveFrameArrived(self.token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

/// 帧回调和主线程共享的状态。
pub struct FrameSink {
    inner: Mutex<FrameSinkInner>,
    closed: Arc<AtomicBool>,
}

struct FrameSinkInner {
    source: SampleSource,
    sender: SyncSender<Msg>,
    paused: Arc<AtomicBool>,
    use_arrival_time: bool,
    checked_clock: bool,
    counters: FrameCounters,
    min_interval: i64,
    last_time: Option<i64>,
    last_texture: Option<ID3D11Texture2D>,
}

impl FrameSink {
    pub fn new(
        _context: ID3D11DeviceContext,
        source: SampleSource,
        sender: SyncSender<Msg>,
        paused: Arc<AtomicBool>,
        fps: u32,
    ) -> Arc<Self> {
        let closed = Arc::new(AtomicBool::new(false));
        let sink = Arc::new(Self {
            inner: Mutex::new(FrameSinkInner {
                source,
                sender,
                paused,
                use_arrival_time: false,
                checked_clock: false,
                counters: FrameCounters::default(),
                min_interval: 10_000_000 / fps.max(1) as i64,
                last_time: None,
                last_texture: None,
            }),
            closed: closed.clone(),
        });
        // 补帧线程：桌面静止或窗口不刷新时，按请求帧率把最新画面继续交给编码器，
        // 这样成片时长不会跟着变短，恒定帧率也稳得住。
        let weak = Arc::downgrade(&sink);
        let _ = std::thread::Builder::new().name("recframe-ticker".to_string()).spawn(move || {
            while !closed.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(1));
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
        });
        sink
    }

    /// 停止补帧线程。
    pub fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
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
            // 暂停期间不拷贝也不入队，帧池里的帧正常释放。
            return Ok(());
        }
        let surface = frame.Surface().map_err(fail("读取帧表面"))?;
        let access: IDirect3DDxgiInterfaceAccess = surface.cast().map_err(fail("读取帧表面"))?;
        let texture: ID3D11Texture2D = unsafe { access.GetInterface() }.map_err(fail("读取帧纹理"))?;
        // 更新“最新画面”，补帧线程会用它；即使这一帧因为太快不入队，纹理也留着。
        self.last_texture = Some(texture.clone());
        if let Some(last) = self.last_time {
            if time - last < self.min_interval * 9 / 10 {
                return Ok(());
            }
        }
        let time = match self.last_time {
            Some(last) if time <= last => last + self.min_interval / 2,
            _ => time,
        };
        let target = self.source.allocate()?;
        self.source.copy_frame(&target, &texture)?;
        if self.sender.try_send(Msg::Video(Threaded(target.sample), time)).is_err() {
            self.counters.dropped += 1;
            return Ok(());
        }
        self.counters.frames += 1;
        self.last_time = Some(time);
        Ok(())
    }

    /// 画面没有变化、新帧没来时，把最新画面按节拍再交一帧，保持恒定帧率。
    fn fill_gap(&mut self) -> Result<()> {
        if self.paused.load(Ordering::Relaxed) {
            return Ok(());
        }
        let Some(last) = self.last_time else { return Ok(()) };
        let Some(texture) = self.last_texture.clone() else { return Ok(()) };
        let wall = qpc_to_100ns(qpc_now());
        if wall - last < self.min_interval {
            return Ok(());
        }
        // 按标称节拍推进时间轴；落后太多（系统卡顿）时才直接对齐当前时钟，避免补帧风暴。
        let time = if wall - last > self.min_interval * 2 { wall } else { last + self.min_interval };
        let target = self.source.allocate()?;
        self.source.copy_frame(&target, &texture)?;
        if self.sender.try_send(Msg::Video(Threaded(target.sample), time)).is_err() {
            self.counters.dropped += 1;
            return Ok(());
        }
        self.counters.duplicated += 1;
        self.last_time = Some(time);
        Ok(())
    }
}
