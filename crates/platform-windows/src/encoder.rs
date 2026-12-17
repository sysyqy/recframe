//! Media Foundation 编码：H.264 画面加 AAC 声音写进 MP4。
//!
//! 写入器在写入线程里创建。帧回调每来一帧就新建一张纹理，把画面拷进去，
//! 再包成带 IMFDXGI 缓冲的样本交给写入线程。


use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::{Mutex, Once};

use recframe_core::error::{Error, Result};
use recframe_core::log;
use windows::core::{Interface, PCWSTR};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Device,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Variant::{VARIANT, VT_UI4};

use crate::win::{fail, wide_path, win_error, Threaded};

pub const AUDIO_RATE: u32 = 48_000;
pub const AUDIO_CHANNELS: u32 = 2;
const AUDIO_BLOCK_ALIGN: u32 = AUDIO_CHANNELS * 2;
const AUDIO_AVG_BYTES: u32 = AUDIO_RATE * AUDIO_BLOCK_ALIGN;
/// eAVEncH264VProfile_Main。
const H264_PROFILE_MAIN: u32 = 77;
/// eAVEncH264VProfile_High。
const H264_PROFILE_HIGH: u32 = 100;


/// AAC 输出码率。不同机器上的编码器支持的档位不一样，按顺序试。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AacBitrate {
    /// 每秒 24000 字节（192 kbps）。
    High,
    /// 每秒 16000 字节（128 kbps）。
    Standard,
    /// 每秒 12000 字节（96 kbps）。
    Low,
}

impl AacBitrate {
    const fn avg_bytes(self) -> u32 {
        match self {
            Self::High => 24_000,
            Self::Standard => 16_000,
            Self::Low => 12_000,
        }
    }

    fn describe(self) -> &'static str {
        match self {
            Self::High => "192 kbps",
            Self::Standard => "128 kbps",
            Self::Low => "96 kbps",
        }
    }
}

/// 写入器的一种配置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WriterConfig {
    /// 允许使用硬件编码器。
    hardware: bool,
    /// H.264 指定 High 档。
    high_profile: bool,
    audio: Option<AacBitrate>,
}

/// 上次录制成功用过的配置，下次优先试它。
static PREFERRED: Mutex<Option<WriterConfig>> = Mutex::new(None);

/// 按优先顺序列出要试的配置。
fn candidate_configs(with_audio: bool) -> Vec<WriterConfig> {
    let mut list = Vec::new();
    if with_audio {
        for hardware in [false, true] {
            for high_profile in [true, false] {
                for audio in [Some(AacBitrate::High), Some(AacBitrate::Standard), Some(AacBitrate::Low)] {
                    list.push(WriterConfig { hardware, high_profile, audio });
                }
            }
        }
    }
    for hardware in [false, true] {
        for high_profile in [true, false] {
            list.push(WriterConfig { hardware, high_profile, audio: None });
        }
    }
    list
}

pub struct EncoderRequest {
    pub path: PathBuf,
    pub device: Threaded<ID3D11Device>,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub audio: bool,
}

pub struct Encoder {
    writer: IMFSinkWriter,
    video_stream: u32,
    audio_stream: Option<u32>,
    frame_duration: i64,
}

/// 一帧画面的去处：一个带 D3D11 纹理的媒体样本。
pub struct SampleTarget {
    pub sample: IMFSample,
    pub texture: ID3D11Texture2D,
}

/// 给帧回调用的样本来源。
pub struct SampleSource {
    device: Threaded<ID3D11Device>,
    width: u32,
    height: u32,
}

fn mf_startup() -> Result<()> {
    static INIT: Once = Once::new();
    let mut failure: Option<windows::core::Error> = None;
    INIT.call_once(|| {
        if let Err(err) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) } {
            failure = Some(err);
        }
    });
    match failure {
        Some(err) => Err(win_error("初始化 Media Foundation", err)),
        None => Ok(()),
    }
}

impl Encoder {
    /// 建好写入器并开始写入。返回的样本来源交给帧回调。
    /// 按优先顺序试配置：硬件编码、H.264 High 档、声音。声音实在加不上就只录画面。
    pub fn create(request: EncoderRequest) -> Result<(Self, SampleSource)> {
        mf_startup()?;
        let mut candidates = candidate_configs(request.audio);
        let preferred = PREFERRED.lock().ok().and_then(|guard| *guard);
        if let Some(config) = preferred.filter(|config| request.audio || config.audio.is_none()) {
            candidates.retain(|item| *item != config);
            candidates.insert(0, config);
        }

        let mut last: Option<Error> = None;
        for config in candidates {
            match build(&request, config) {
                Ok(built) => {
                    if let Ok(mut guard) = PREFERRED.lock() {
                        *guard = Some(config);
                    }
                    log::info(format!(
                        "写入器就绪：硬件编码{}，H.264 {} 档，声音{}",
                        if config.hardware { "开" } else { "关" },
                        if config.high_profile { "High" } else { "Main" },
                        config.audio.map(AacBitrate::describe).unwrap_or("关")
                    ));
                    return Ok(built);
                }
                Err(err) => {
                    log::info(format!(
                        "写入器配置不可用（硬件编码{}，H.264 {} 档，声音{}）：{err}",
                        if config.hardware { "开" } else { "关" },
                        if config.high_profile { "High" } else { "Main" },
                        config.audio.map(AacBitrate::describe).unwrap_or("关")
                    ));
                    last = Some(err);
                    let _ = std::fs::remove_file(&request.path);
                }
            }
        }
        Err(last.unwrap_or_else(|| Error::message("创建写入器", "没有可用的配置")))
    }

    pub fn has_audio(&self) -> bool {
        self.audio_stream.is_some()
    }

    pub fn write_video(&self, sample: &IMFSample, time: i64) -> Result<()> {
        unsafe {
            sample.SetSampleTime(time).map_err(fail("写入画面时间戳"))?;
            sample.SetSampleDuration(self.frame_duration).map_err(fail("写入画面时长"))?;
            self.writer.WriteSample(self.video_stream, sample).map_err(fail("写入画面帧"))?;
        }
        Ok(())
    }

    pub fn write_audio(&self, pcm: &[u8], time: i64, duration: i64) -> Result<()> {
        let Some(stream) = self.audio_stream else {
            return Ok(());
        };
        if pcm.is_empty() {
            return Ok(());
        }
        unsafe {
            let buffer = MFCreateMemoryBuffer(pcm.len() as u32).map_err(fail("创建音频缓冲"))?;
            let mut data: *mut u8 = null_mut();
            buffer.Lock(&mut data, None, None).map_err(fail("锁定音频缓冲"))?;
            if data.is_null() {
                let _ = buffer.Unlock();
                return Err(Error::message("锁定音频缓冲", "返回空指针"));
            }
            std::ptr::copy_nonoverlapping(pcm.as_ptr(), data, pcm.len());
            buffer.Unlock().map_err(fail("解锁音频缓冲"))?;
            buffer.SetCurrentLength(pcm.len() as u32).map_err(fail("设置音频缓冲长度"))?;
            let sample = MFCreateSample().map_err(fail("创建音频样本"))?;
            sample.AddBuffer(&buffer).map_err(fail("装填音频样本"))?;
            sample.SetSampleTime(time).map_err(fail("写入音频时间戳"))?;
            sample.SetSampleDuration(duration).map_err(fail("写入音频时长"))?;
            self.writer.WriteSample(stream, &sample).map_err(fail("写入音频包"))?;
        }
        Ok(())
    }

    pub fn finish(self) -> Result<()> {
        unsafe { self.writer.Finalize() }.map_err(fail("收尾 MP4"))?;
        Ok(())
    }
}

/// 画面码率：按分辨率和帧率给每像素每帧 0.07 位，限制在 2–20 Mbps。
fn video_bitrate(request: &EncoderRequest) -> u32 {
    let pixels_per_second = request.width as u64 * request.height as u64 * request.fps.max(1) as u64;
    let bits = pixels_per_second * 7 / 100;
    bits.clamp(2_000_000, 20_000_000) as u32
}

fn build(request: &EncoderRequest, config: WriterConfig) -> Result<(Encoder, SampleSource)> {
    unsafe {
        let mut manager = None;
        let mut token = 0u32;
        MFCreateDXGIDeviceManager(&mut token, &mut manager).map_err(fail("创建 DXGI 设备管理器"))?;
        let manager = manager.ok_or_else(|| Error::message("创建 DXGI 设备管理器", "返回空对象"))?;
        manager.ResetDevice(&request.device.0, token).map_err(fail("绑定显卡设备"))?;

        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 2).map_err(fail("创建写入器属性"))?;
        let attributes = attributes.ok_or_else(|| Error::message("创建写入器属性", "返回空对象"))?;
        attributes
            .SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &manager)
            .map_err(fail("设置写入器显卡管理器"))?;
        if config.hardware {
            attributes
                .SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)
                .map_err(fail("开启硬件编码"))?;
        }

        let path = wide_path(&request.path);
        let writer = MFCreateSinkWriterFromURL(PCWSTR(path.as_ptr()), None::<&IMFByteStream>, &attributes)
            .map_err(fail("创建 MP4 写入器"))?;

        let video_output = MFCreateMediaType().map_err(fail("创建画面输出类型"))?;
        video_output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(fail("设置画面类型"))?;
        video_output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264).map_err(fail("设置画面编码"))?;
        set_video_format(&video_output, request)?;
        video_output.SetUINT32(&MF_MT_AVG_BITRATE, video_bitrate(request)).map_err(fail("设置画面码率"))?;
        video_output
            .SetUINT32(&MF_MT_MPEG2_PROFILE, if config.high_profile { H264_PROFILE_HIGH } else { H264_PROFILE_MAIN })
            .map_err(fail("设置 H.264 档位"))?;
        let keyframe_spacing = request.fps.max(1) * 2;
        video_output
            .SetUINT32(&MF_MT_MAX_KEYFRAME_SPACING, keyframe_spacing)
            .map_err(fail("设置关键帧间隔"))?;
        let video_stream = writer.AddStream(&video_output).map_err(fail("添加画面流"))?;

        let video_input = MFCreateMediaType().map_err(fail("创建画面输入类型"))?;
        video_input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(fail("设置画面类型"))?;
        video_input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(fail("设置画面像素格式"))?;
        set_video_format(&video_input, request)?;
        writer
            .SetInputMediaType(video_stream, &video_input, None::<&IMFAttributes>)
            .map_err(fail("设置画面输入类型"))?;
        set_keyframe_interval(&writer, video_stream, keyframe_spacing);
        log_pipeline(&writer, video_stream, "画面");

        let audio_stream = match config.audio {
            Some(bitrate) => Some(add_audio(&writer, bitrate)?),
            None => None,
        };
        if let Some(stream) = audio_stream {
            log_pipeline(&writer, stream, "声音");
        }

        writer.BeginWriting().map_err(fail("开始写入 MP4"))?;

        let source = SampleSource {
            device: Threaded(request.device.0.clone()),
            width: request.width,
            height: request.height,
        };
        let encoder = Encoder {
            writer,
            video_stream,
            audio_stream,
            frame_duration: 10_000_000 / request.fps.max(1) as i64,
        };
        Ok((encoder, source))
    }
}

unsafe fn set_video_format(media_type: &IMFMediaType, request: &EncoderRequest) -> Result<()> {
    let size = ((request.width as u64) << 32) | request.height as u64;
    let rate = ((request.fps.max(1) as u64) << 32) | 1;
    media_type.SetUINT64(&MF_MT_FRAME_SIZE, size).map_err(fail("设置画面尺寸"))?;
    media_type.SetUINT64(&MF_MT_FRAME_RATE, rate).map_err(fail("设置帧率"))?;
    media_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1).map_err(fail("设置像素宽高比"))?;
    media_type
        .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
        .map_err(fail("设置逐行扫描"))?;
    Ok(())
}

/// 加一条 AAC 音轨。输出类型按 Microsoft 文档的写法填：位深、采样率、声道数、码率和 AAC 规格。
unsafe fn add_audio(writer: &IMFSinkWriter, bitrate: AacBitrate) -> Result<u32> {
    let output = MFCreateMediaType().map_err(fail("创建音频输出类型"))?;
    output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(fail("设置音频类型"))?;
    output.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC).map_err(fail("设置音频编码"))?;
    output.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).map_err(fail("设置音频位深"))?;
    output.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, AUDIO_RATE).map_err(fail("设置音频采样率"))?;
    output.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, AUDIO_CHANNELS).map_err(fail("设置音频声道数"))?;
    output
        .SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bitrate.avg_bytes())
        .map_err(fail("设置音频码率"))?;
    output
        .SetUINT32(&MF_MT_AAC_AUDIO_PROFILE_LEVEL_INDICATION, 0x29)
        .map_err(fail("设置 AAC 规格"))?;
    output.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0).map_err(fail("设置 AAC 负载类型"))?;
    let stream = writer.AddStream(&output).map_err(fail("添加音频流"))?;

    let input = MFCreateMediaType().map_err(fail("创建音频输入类型"))?;
    input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(fail("设置音频类型"))?;
    input.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM).map_err(fail("设置音频采样格式"))?;
    input.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).map_err(fail("设置音频位深"))?;
    input.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, AUDIO_RATE).map_err(fail("设置音频采样率"))?;
    input.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, AUDIO_CHANNELS).map_err(fail("设置音频声道数"))?;
    input.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, AUDIO_BLOCK_ALIGN).map_err(fail("设置音频块对齐"))?;
    input.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, AUDIO_AVG_BYTES).map_err(fail("设置音频码率"))?;
    writer
        .SetInputMediaType(stream, &input, None::<&IMFAttributes>)
        .map_err(fail("设置音频输入类型"))?;
    Ok(stream)
}

/// 把某条流的转换链写进日志，排查用的是哪个编码器。
unsafe fn log_pipeline(writer: &IMFSinkWriter, stream: u32, label: &str) {
    let Ok(ex) = writer.cast::<IMFSinkWriterEx>() else {
        return;
    };
    for index in 0..4 {
        let mut transform = None;
        if ex.GetTransformForStream(stream, index, None, &mut transform).is_err() {
            break;
        }
        let Some(transform) = transform else {
            continue;
        };
        let name = match transform.GetAttributes() {
            Ok(attrs) => {
                let mut buffer = [0u16; 256];
                let mut length = 0u32;
                match attrs.GetString(&MFT_FRIENDLY_NAME_Attribute, &mut buffer, Some(&mut length)) {
                    Ok(()) => String::from_utf16_lossy(&buffer[..(length as usize).min(buffer.len())]),
                    Err(_) => String::new(),
                }
            }
            Err(_) => String::new(),
        };
        log::info(format!("{label}转换 {index}：{}", if name.is_empty() { "（无名称）" } else { &name }));
    }
}

/// 让编码器每 `frames` 帧出一个关键帧。拿不到编码器时只记日志，不影响录制。
unsafe fn set_keyframe_interval(writer: &IMFSinkWriter, stream: u32, frames: u32) {
    let Ok(ex) = writer.cast::<IMFSinkWriterEx>() else {
        return;
    };
    let mut transform = None;
    if ex.GetTransformForStream(stream, 0, None, &mut transform).is_err() {
        return;
    }
    let Some(transform) = transform else {
        return;
    };
    let Ok(api) = transform.cast::<ICodecAPI>() else {
        return;
    };
    let mut value = VARIANT::default();
    {
        let inner = &mut *value.Anonymous.Anonymous;
        inner.vt = VT_UI4;
        inner.Anonymous.ulVal = frames;
    }
    if let Err(err) = api.SetValue(&CODECAPI_AVEncVideoMaxKeyframeDistance, &value) {
        log::info(format!("设置关键帧间隔失败，不影响录制：{err}"));
    }
}

impl SampleSource {
    /// 申请一个空样本：新建一张 D3D11 纹理，包成 DXGI 缓冲再装进样本。
    pub fn allocate(&self) -> Result<SampleTarget> {
        unsafe {
            if std::env::var("RECFRAME_CPU_SAMPLE").as_deref() == Ok("1") {
                let bytes = self.width * self.height * 4;
                let buffer = MFCreateMemoryBuffer(bytes).map_err(fail("创建内存缓冲"))?;
                let mut data: *mut u8 = null_mut();
                buffer.Lock(&mut data, None, None).map_err(fail("锁定内存缓冲"))?;
                if !data.is_null() {
                    std::ptr::write_bytes(data, 0, bytes as usize);
                }
                buffer.Unlock().map_err(fail("解锁内存缓冲"))?;
                buffer.SetCurrentLength(bytes).map_err(fail("设置内存缓冲长度"))?;
                let sample = MFCreateSample().map_err(fail("创建画面样本"))?;
                sample.AddBuffer(&buffer).map_err(fail("装填画面样本"))?;
                let desc = D3D11_TEXTURE2D_DESC {
                    Width: self.width,
                    Height: self.height,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: 0,
                    CPUAccessFlags: 0,
                    MiscFlags: 0,
                };
                let mut texture = None;
                self.device.0.CreateTexture2D(&desc, None, Some(&mut texture)).map_err(fail("创建帧纹理"))?;
                let texture = texture.ok_or_else(|| Error::message("创建帧纹理", "返回空纹理"))?;
                return Ok(SampleTarget { sample, texture });
            }
            let desc = D3D11_TEXTURE2D_DESC {
                Width: self.width,
                Height: self.height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: 0,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut texture = None;
            self.device.0.CreateTexture2D(&desc, None, Some(&mut texture)).map_err(fail("创建帧纹理"))?;
            let texture = texture.ok_or_else(|| Error::message("创建帧纹理", "返回空纹理"))?;
            let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, &texture, 0, false)
                .map_err(fail("把纹理包成 DXGI 缓冲"))?;
            // DXGI 表面缓冲默认长度是 0，不填长度时 Sink Writer 写入返回 E_INVALIDARG。
            let buffer_2d: IMF2DBuffer = buffer.cast().map_err(fail("查询二维缓冲"))?;
            let length = buffer_2d.GetContiguousLength().map_err(fail("读取缓冲长度"))?;
            buffer.SetCurrentLength(length).map_err(fail("设置画面缓冲长度"))?;
            let sample = MFCreateSample().map_err(fail("创建画面样本"))?;
            sample.AddBuffer(&buffer).map_err(fail("装填画面样本"))?;
            sample.SetSampleDuration(0).ok();
            Ok(SampleTarget { sample, texture })
        }
    }
}