//! WASAPI 环回采集系统声音，统一转成 48 kHz 立体声 16 位 PCM。

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use recframe_core::error::{Error, Result};
use recframe_core::log;
use windows::core::{GUID, IUnknown};
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
    WAVEFORMATEXTENSIBLE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};

use crate::encoder::{AUDIO_CHANNELS, AUDIO_RATE};
use crate::recorder::Msg;
use crate::win::{fail, qpc_to_100ns};

pub struct AudioPacket {
    /// 第一个采样在系统时钟上的位置（100 纳秒）。
    pub time_100ns: i64,
    /// 48 kHz 立体声交错。
    pub pcm: Vec<i16>,
}

const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;
const SUBTYPE_PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const SUBTYPE_IEEE_FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

#[derive(Clone, Copy)]
struct SourceFormat {
    channels: usize,
    rate: u32,
    block_align: usize,
    bits: u16,
    float: bool,
}

/// 起一个线程采系统声音。出错时只记日志，本次录制没有声音。
pub fn spawn(sender: SyncSender<Msg>, stop: Arc<AtomicBool>) -> Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("recframe-audio".to_string())
        .spawn(move || {
            if let Err(err) = capture(&sender, &stop) {
                log::error(format!("系统声音采集失败，本次录制没有声音：{err}"));
            }
        })
        .map_err(|err| Error::message("创建音频线程", err.to_string()))
}

fn capture(sender: &SyncSender<Msg>, stop: &AtomicBool) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().map_err(fail("初始化音频线程 COM"))?;
    let result = unsafe { capture_loop(sender, stop) };
    unsafe { CoUninitialize() };
    result
}

unsafe fn capture_loop(sender: &SyncSender<Msg>, stop: &AtomicBool) -> Result<()> {
    let enumerator: IMMDeviceEnumerator =
        CoCreateInstance(&MMDeviceEnumerator, None::<&IUnknown>, CLSCTX_ALL).map_err(fail("创建音频设备枚举器"))?;
    let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).map_err(fail("读取默认播放设备"))?;
    let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(fail("激活音频客户端"))?;

    let mix = client.GetMixFormat().map_err(fail("读取混音格式"))?;
    client
        .Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 10_000_000, 0, mix, None)
        .map_err(fail("初始化环回采集"))?;
    let format = read_format(mix);
    CoTaskMemFree(Some(mix as *const c_void));
    let format = format?;

    let capture: IAudioCaptureClient = client.GetService().map_err(fail("读取采集客户端"))?;
    client.Start().map_err(fail("启动环回采集"))?;
    log::info(format!(
        "系统声音采集已启动：{} Hz，{} 声道，{} 位{}",
        format.rate,
        format.channels,
        format.bits,
        if format.float { "浮点" } else { "整数" }
    ));

    let mut converter = Converter::new(format);
    let mut dropped = 0u64;
    let result = loop {
        if stop.load(Ordering::Relaxed) {
            break Ok(());
        }
        let available = match capture.GetNextPacketSize() {
            Ok(size) => size,
            Err(err) => break Err(crate::win::win_error("读取音频包大小", err)),
        };
        if available == 0 {
            thread::sleep(Duration::from_millis(5));
            continue;
        }
        let mut data: *mut u8 = null_mut();
        let mut frames = 0u32;
        let mut flags = 0u32;
        let mut qpc = 0u64;
        if let Err(err) = capture.GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut qpc)) {
            break Err(crate::win::win_error("读取音频包", err));
        }
        let silent = flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
        let byte_len = frames as usize * format.block_align;
        let pcm = if silent || data.is_null() || byte_len == 0 {
            converter.silence(frames as usize)
        } else {
            converter.convert(std::slice::from_raw_parts(data, byte_len), frames as usize)
        };
        if let Err(err) = capture.ReleaseBuffer(frames) {
            break Err(crate::win::win_error("归还音频包", err));
        }
        if pcm.is_empty() {
            continue;
        }
        let packet = AudioPacket { time_100ns: qpc_to_100ns(qpc as i64), pcm };
        if sender.try_send(Msg::Audio(packet)).is_err() {
            dropped += 1;
            if dropped == 1 {
                log::error("音频包来不及处理，开始丢弃");
            }
        }
    };
    let _ = client.Stop();
    result
}

unsafe fn read_format(mix: *const WAVEFORMATEX) -> Result<SourceFormat> {
    if mix.is_null() {
        return Err(Error::message("读取混音格式", "返回空指针"));
    }
    let base = *mix;
    let mut float = base.wFormatTag == 3;
    let mut bits = base.wBitsPerSample;
    if base.wFormatTag == WAVE_FORMAT_EXTENSIBLE {
        let extended = &*(mix as *const WAVEFORMATEXTENSIBLE);
        let subformat = extended.SubFormat;
        if subformat == SUBTYPE_IEEE_FLOAT {
            float = true;
        } else if subformat == SUBTYPE_PCM {
            float = false;
        } else {
            return Err(Error::message("读取混音格式", "不支持的子格式"));
        }
        bits = base.wBitsPerSample;
    }
    if bits != 16 && bits != 32 {
        return Err(Error::message("读取混音格式", format!("不支持 {} 位采样", bits)));
    }
    if base.nChannels == 0 || base.nBlockAlign == 0 || base.nSamplesPerSec == 0 {
        return Err(Error::message("读取混音格式", "声道数、块对齐或采样率为 0"));
    }
    Ok(SourceFormat {
        channels: base.nChannels as usize,
        rate: base.nSamplesPerSec,
        block_align: base.nBlockAlign as usize,
        bits,
        float,
    })
}

struct Converter {
    format: SourceFormat,
    phase: f64,
}

impl Converter {
    fn new(format: SourceFormat) -> Self {
        Self { format, phase: 0.0 }
    }

    fn convert(&mut self, bytes: &[u8], frames: usize) -> Vec<i16> {
        let stereo = self.decode(bytes, frames);
        if self.format.rate == AUDIO_RATE {
            return stereo.iter().map(|sample| to_i16(*sample)).collect();
        }
        self.resample(&stereo)
    }

    fn silence(&mut self, frames: usize) -> Vec<i16> {
        if self.format.rate == AUDIO_RATE {
            return vec![0i16; frames * AUDIO_CHANNELS as usize];
        }
        self.resample(&vec![0.0f32; frames * 2])
    }

    /// 任意声道数混成左右两路。
    fn decode(&self, bytes: &[u8], frames: usize) -> Vec<f32> {
        let bytes_per_sample = (self.format.bits / 8) as usize;
        let mut out = Vec::with_capacity(frames * 2);
        for frame in 0..frames {
            let base = frame * self.format.block_align;
            let mut left = 0.0f32;
            let mut right = 0.0f32;
            let mut left_count = 0usize;
            let mut right_count = 0usize;
            for channel in 0..self.format.channels {
                let value = read_sample(bytes, base + channel * bytes_per_sample, &self.format);
                if channel % 2 == 0 {
                    left += value;
                    left_count += 1;
                } else {
                    right += value;
                    right_count += 1;
                }
            }
            if left_count > 0 {
                left /= left_count as f32;
            }
            right = if right_count == 0 { left } else { right / right_count as f32 };
            out.push(left);
            out.push(right);
        }
        out
    }

    /// 线性插值重采样到 48 kHz。
    fn resample(&mut self, stereo: &[f32]) -> Vec<i16> {
        let step = self.format.rate as f64 / AUDIO_RATE as f64;
        let frames = stereo.len() / 2;
        let mut out = Vec::with_capacity((frames as f64 / step) as usize * 2 + 2);
        let mut position = self.phase;
        while position < frames as f64 {
            let index = position.floor() as usize;
            let fraction = (position - index as f64) as f32;
            let next = if index + 1 < frames { index + 1 } else { index };
            for channel in 0..2 {
                let a = stereo[index * 2 + channel];
                let b = stereo[next * 2 + channel];
                out.push(to_i16(a + (b - a) * fraction));
            }
            position += step;
        }
        self.phase = position - frames as f64;
        out
    }
}

fn read_sample(bytes: &[u8], offset: usize, format: &SourceFormat) -> f32 {
    if format.float {
        if offset + 4 > bytes.len() {
            return 0.0;
        }
        f32::from_le_bytes([bytes[offset], bytes[offset + 1], bytes[offset + 2], bytes[offset + 3]])
    } else if format.bits == 16 {
        if offset + 2 > bytes.len() {
            return 0.0;
        }
        i16::from_le_bytes([bytes[offset], bytes[offset + 1]]) as f32 / 32768.0
    } else {
        if offset + 4 > bytes.len() {
            return 0.0;
        }
        i32::from_le_bytes([bytes[offset], bytes[offset + 1], bytes[offset + 2], bytes[offset + 3]]) as f32
            / 2_147_483_648.0
    }
}

fn to_i16(value: f32) -> i16 {
    (value.clamp(-1.0, 1.0) * 32767.0) as i16
}