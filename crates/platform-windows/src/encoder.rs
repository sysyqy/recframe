//! Media Foundation 编码：H.264 画面（NV12 硬件直通优先，支持自定义码率）加 AAC 声音写进 MP4。

use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::{Mutex, Once};

use recframe_core::error::{Error, Result};
use recframe_core::log;
use recframe_core::settings::VideoCodec;
use windows::core::{Interface, GUID, PCWSTR};
use windows::Win32::Graphics::Direct3D11::ID3D11Device;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Variant::{VARIANT, VT_BOOL, VT_UI4};

use crate::win::{fail, wide_path, win_error, Threaded};

pub const AUDIO_RATE: u32 = 48_000;
pub const AUDIO_CHANNELS: u32 = 2;
const AUDIO_BLOCK_ALIGN: u32 = AUDIO_CHANNELS * 2;
const AUDIO_AVG_BYTES: u32 = AUDIO_RATE * AUDIO_BLOCK_ALIGN;
/// eAVEncH264VProfile_Main。
const H264_PROFILE_MAIN: u32 = 77;
/// eAVEncH264VProfile_High。
const H264_PROFILE_HIGH: u32 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AacBitrate {
    High,
    Standard,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WriterConfig {
    codec: VideoCodec,
    hardware: bool,
    high_profile: bool,
    audio: Option<AacBitrate>,
}

static PREFERRED: Mutex<Option<WriterConfig>> = Mutex::new(None);

fn candidate_configs(codec: VideoCodec, with_audio: bool) -> Vec<WriterConfig> {
    let mut list = Vec::new();
    let codecs: &[VideoCodec] = match codec {
        VideoCodec::Hevc => &[VideoCodec::Hevc, VideoCodec::H264],
        VideoCodec::H264 => &[VideoCodec::H264],
    };
    if with_audio {
        for &c in codecs {
            for hardware in [true, false] {
                if c == VideoCodec::Hevc && !hardware {
                    continue;
                }
                for high_profile in [true, false] {
                    if c == VideoCodec::Hevc && !high_profile {
                        continue;
                    }
                    for audio in [Some(AacBitrate::High), Some(AacBitrate::Standard), Some(AacBitrate::Low)] {
                        list.push(WriterConfig { codec: c, hardware, high_profile, audio });
                    }
                }
            }
        }
    }
    for &c in codecs {
        for hardware in [true, false] {
            if c == VideoCodec::Hevc && !hardware {
                continue;
            }
            for high_profile in [true, false] {
                if c == VideoCodec::Hevc && !high_profile {
                    continue;
                }
                list.push(WriterConfig { codec: c, hardware, high_profile, audio: None });
            }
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
    pub codec: VideoCodec,
    pub quality_vbr: bool,
    pub bitrate_bps: u32,
    pub input_nv12: bool,
    pub audio: bool,
}

pub struct Encoder {
    writer: IMFSinkWriter,
    video_stream: u32,
    audio_stream: Option<u32>,
    frame_duration: i64,
}

/// 后台预热 Media Foundation，降低首次按下录屏热键时的 DLL 加载延迟。
pub fn warmup_mf() {
    let _ = mf_startup();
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
    pub fn create(request: EncoderRequest) -> Result<Self> {
        mf_startup()?;
        let mut candidates = candidate_configs(request.codec, request.audio);
        let preferred = PREFERRED.lock().ok().and_then(|guard| *guard);
        if let Some(config) = preferred.filter(|config| config.codec == request.codec && (request.audio || config.audio.is_none())) {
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
                    let codec_label = match config.codec {
                        VideoCodec::Hevc => "H.265/HEVC",
                        VideoCodec::H264 => if config.high_profile { "H.264 High" } else { "H.264 Main" },
                    };
                    let rate_label = if request.quality_vbr {
                        "智能画质 VBR (Q80)".to_string()
                    } else {
                        format!("固定码率 {:.1} Mbps", request.bitrate_bps as f64 / 1_000_000.0)
                    };
                    log::info(format!(
                        "写入器就绪：硬件编码{}，{}，{}，{}，声音{}",
                        if config.hardware { "开" } else { "关" },
                        if request.input_nv12 { "NV12" } else { "RGB32" },
                        codec_label,
                        rate_label,
                        config.audio.map(AacBitrate::describe).unwrap_or("关")
                    ));
                    return Ok(built);
                }
                Err(err) => {
                    log::info(format!(
                        "写入器配置不可用（{:?}，硬件编码{}，{}，声音{}）：{err}",
                        config.codec,
                        if config.hardware { "开" } else { "关" },
                        if request.input_nv12 { "NV12" } else { "RGB32" },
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

fn build(request: &EncoderRequest, config: WriterConfig) -> Result<Encoder> {
    unsafe {
        let mut manager = None;
        let mut token = 0u32;
        MFCreateDXGIDeviceManager(&mut token, &mut manager).map_err(fail("创建 DXGI 设备管理器"))?;
        let manager = manager.ok_or_else(|| Error::message("创建 DXGI 设备管理器", "返回空对象"))?;
        manager.ResetDevice(&request.device.0, token).map_err(fail("绑定显卡设备"))?;

        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 3).map_err(fail("创建写入器属性"))?;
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

        let bitrate = request.bitrate_bps.clamp(1_000_000, 200_000_000);
        let video_output = MFCreateMediaType().map_err(fail("创建画面输出类型"))?;
        video_output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(fail("设置画面类型"))?;
        let output_subtype = match config.codec {
            VideoCodec::Hevc => MFVideoFormat_HEVC,
            VideoCodec::H264 => MFVideoFormat_H264,
        };
        video_output.SetGUID(&MF_MT_SUBTYPE, &output_subtype).map_err(fail("设置画面编码"))?;
        set_video_format(&video_output, request)?;
        video_output.SetUINT32(&MF_MT_AVG_BITRATE, bitrate).map_err(fail("设置画面码率"))?;
        if config.codec == VideoCodec::H264 {
            video_output
                .SetUINT32(&MF_MT_MPEG2_PROFILE, if config.high_profile { H264_PROFILE_HIGH } else { H264_PROFILE_MAIN })
                .map_err(fail("设置 H.264 档位"))?;
        }
        // 4 秒关键帧间隔：静止桌面显著降低 I 帧体积，同时保持拖拽定位顺滑。
        let keyframe_spacing = request.fps.max(1) * 4;
        video_output
            .SetUINT32(&MF_MT_MAX_KEYFRAME_SPACING, keyframe_spacing)
            .map_err(fail("设置关键帧间隔"))?;
        let _ = video_output.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32);
        let _ = video_output.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32);
        let _ = video_output.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32);
        let _ = video_output.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32);
        let video_stream = writer.AddStream(&video_output).map_err(fail("添加画面流"))?;

        let video_input = MFCreateMediaType().map_err(fail("创建画面输入类型"))?;
        video_input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(fail("设置画面类型"))?;
        let input_subtype = if request.input_nv12 {
            MFVideoFormat_NV12
        } else {
            MFVideoFormat_RGB32
        };
        video_input.SetGUID(&MF_MT_SUBTYPE, &input_subtype).map_err(fail("设置画面像素格式"))?;
        set_video_format(&video_input, request)?;
        if request.input_nv12 {
            let _ = video_input.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32);
            let _ = video_input.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32);
            let _ = video_input.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32);
            let _ = video_input.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32);
        }
        writer
            .SetInputMediaType(video_stream, &video_input, None::<&IMFAttributes>)
            .map_err(fail("设置画面输入类型"))?;
        configure_encoder(&writer, video_stream, config.codec, keyframe_spacing, request.quality_vbr, bitrate);
        log_pipeline(&writer, video_stream, "画面");

        let audio_stream = match config.audio {
            Some(audio_bitrate) => Some(add_audio(&writer, audio_bitrate)?),
            None => None,
        };
        if let Some(stream) = audio_stream {
            log_pipeline(&writer, stream, "声音");
        }

        writer.BeginWriting().map_err(fail("开始写入 MP4"))?;

        Ok(Encoder {
            writer,
            video_stream,
            audio_stream,
            frame_duration: 10_000_000 / request.fps.max(1) as i64,
        })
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
        let (name, clsid, d3d11_aware, is_async) = match transform.GetAttributes() {
            Ok(attrs) => {
                let mut buffer = [0u16; 256];
                let mut length = 0u32;
                let friendly = match attrs.GetString(&MFT_FRIENDLY_NAME_Attribute, &mut buffer, Some(&mut length)) {
                    Ok(()) => String::from_utf16_lossy(&buffer[..(length as usize).min(buffer.len())]),
                    Err(_) => String::new(),
                };
                let guid = attrs.GetGUID(&MFT_TRANSFORM_CLSID_Attribute).ok();
                let d3d11 = attrs.GetUINT32(&MF_SA_D3D11_AWARE).ok().map(|v| v != 0);
                let async_mft = attrs.GetUINT32(&MF_TRANSFORM_ASYNC).ok().map(|v| v != 0);
                (friendly, guid, d3d11, async_mft)
            }
            Err(_) => (String::new(), None, None, None),
        };
        let base = match (name.is_empty(), clsid) {
            (false, Some(g)) => format!("{name} ({g:?})"),
            (false, None) => name,
            (true, Some(g)) => format!("{g:?}"),
            (true, None) => "（无名称）".to_string(),
        };
        let d3d_tag = match d3d11_aware {
            Some(true) => "，D3D11硬件=是",
            Some(false) => "，D3D11硬件=否",
            None => "",
        };
        let async_tag = if is_async == Some(true) { "，异步MFT" } else { "" };
        log::info(format!("{label}转换 {index}：{base}{d3d_tag}{async_tag}"));
    }
}

unsafe fn set_u32_prop(api: &ICodecAPI, key: &GUID, val: u32) {
    let mut value = VARIANT::default();
    {
        let inner = &mut *value.Anonymous.Anonymous;
        inner.vt = VT_UI4;
        inner.Anonymous.ulVal = val;
    }
    let _ = api.SetValue(key, &value);
}

unsafe fn set_bool_prop(api: &ICodecAPI, key: &GUID, val: bool) {
    let mut value = VARIANT::default();
    {
        let inner = &mut *value.Anonymous.Anonymous;
        inner.vt = VT_BOOL;
        inner.Anonymous.boolVal = if val {
            windows::Win32::Foundation::VARIANT_TRUE
        } else {
            windows::Win32::Foundation::VARIANT_FALSE
        };
    }
    let _ = api.SetValue(key, &value);
}

/// 枚举转换链并给支持 ICodecAPI 的视频编码器配置智能画质 VBR / 固定码率、CABAC 与关键帧间隔。
unsafe fn configure_encoder(
    writer: &IMFSinkWriter,
    stream: u32,
    codec: VideoCodec,
    keyframe_frames: u32,
    quality_vbr: bool,
    bitrate_bps: u32,
) {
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
        let Ok(api) = transform.cast::<ICodecAPI>() else {
            continue;
        };
        set_u32_prop(&api, &CODECAPI_AVEncVideoMaxKeyframeDistance, keyframe_frames);
        set_u32_prop(&api, &CODECAPI_AVEncCommonQualityVsSpeed, 70);
        if codec == VideoCodec::H264 {
            set_bool_prop(&api, &CODECAPI_AVEncH264CABACEnable, true);
        }
        if quality_vbr {
            set_u32_prop(
                &api,
                &CODECAPI_AVEncCommonRateControlMode,
                eAVEncCommonRateControlMode_Quality.0 as u32,
            );
            set_u32_prop(&api, &CODECAPI_AVEncCommonQuality, 80);
        } else {
            set_u32_prop(
                &api,
                &CODECAPI_AVEncCommonRateControlMode,
                eAVEncCommonRateControlMode_UnconstrainedVBR.0 as u32,
            );
            set_u32_prop(&api, &CODECAPI_AVEncCommonMeanBitRate, bitrate_bps);
            set_u32_prop(&api, &CODECAPI_AVEncCommonMaxBitRate, bitrate_bps.saturating_mul(3) / 2);
        }
    }
}
