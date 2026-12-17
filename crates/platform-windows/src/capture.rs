//! 显卡设备和 Windows Graphics Capture 采集。
//!
//! 帧回调在 WGC 的线程池线程上执行：把新帧拷进编码器分配的样本，再经通道交给写入线程。

use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex};

use recframe_core::error::{Error, Result};
use recframe_core::log;
use windows::core::{factory, IInspectable, Interface};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, D3D11_BOX, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    ID3D11Device, ID3D11DeviceContext, ID3D11Resource, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

use crate::encoder::SampleSource;
use crate::recorder::Msg;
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
        let inspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }.map_err(fail("创建 WinRT 图形设备"))?;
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

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameCounters {
    pub frames: u64,
    pub dropped: u64,
    pub errors: u64,
}

/// 帧回调和主线程共享的状态。
pub struct FrameSink {
    inner: Mutex<FrameSinkInner>,
}

struct FrameSinkInner {
    context: Threaded<ID3D11DeviceContext>,
    source: SampleSource,
    sender: SyncSender<Msg>,
    use_arrival_time: bool,
    checked_clock: bool,
    counters: FrameCounters,
}

impl FrameSink {
    pub fn new(context: ID3D11DeviceContext, source: SampleSource, sender: SyncSender<Msg>) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(FrameSinkInner {
                context: Threaded(context),
                source,
                sender,
                use_arrival_time: false,
                checked_clock: false,
                counters: FrameCounters::default(),
            }),
        })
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

        let surface = frame.Surface().map_err(fail("读取帧表面"))?;
        let access: IDirect3DDxgiInterfaceAccess = surface.cast().map_err(fail("读取帧表面"))?;
        let texture: ID3D11Texture2D = unsafe { access.GetInterface() }.map_err(fail("读取帧纹理"))?;
        let target = self.source.allocate()?;
        if std::env::var("RECFRAME_CPU_SAMPLE").as_deref() != Ok("1") {
            copy_into(&self.context.0, &target.texture, &texture)?;
        }
        if self.sender.try_send(Msg::Video(Threaded(target.sample), time)).is_err() {
            self.counters.dropped += 1;
            return Ok(());
        }
        self.counters.frames += 1;
        Ok(())
    }
}

/// 把源纹理拷进目标纹理。尺寸不同时只拷重叠的部分，不拉伸。
fn copy_into(context: &ID3D11DeviceContext, target: &ID3D11Texture2D, source: &ID3D11Texture2D) -> Result<()> {
    let target_resource: ID3D11Resource = target.cast().map_err(fail("转换目标纹理"))?;
    let source_resource: ID3D11Resource = source.cast().map_err(fail("转换源纹理"))?;
    let mut target_desc: D3D11_TEXTURE2D_DESC = unsafe { std::mem::zeroed() };
    let mut source_desc: D3D11_TEXTURE2D_DESC = unsafe { std::mem::zeroed() };
    unsafe {
        target.GetDesc(&mut target_desc);
        source.GetDesc(&mut source_desc);
    }
    let region = D3D11_BOX {
        left: 0,
        top: 0,
        front: 0,
        right: target_desc.Width.min(source_desc.Width),
        bottom: target_desc.Height.min(source_desc.Height),
        back: 1,
    };
    unsafe { context.CopySubresourceRegion(&target_resource, 0, 0, 0, 0, &source_resource, 0, Some(&region)) };
    Ok(())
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
        width: u32,
        height: u32,
        sink: Arc<FrameSink>,
    ) -> Result<Self> {
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device.winrt,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            POOL_BUFFERS,
            SizeInt32 { Width: width as i32, Height: height as i32 },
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