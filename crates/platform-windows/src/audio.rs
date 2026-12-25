//! WASAPI 采集：系统环回声音与麦克风，统一转成 48 kHz 立体声 16 位 PCM，在同一个线程里混合后交给写入线程。

use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use recframe_core::error::{Error, Result};
use recframe_core::log;
use windows::core::{GUID, IUnknown, PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceCollection,
    IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
    DEVICE_STATE_ACTIVE, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};

use crate::encoder::{AUDIO_CHANNELS, AUDIO_RATE};
use crate::recorder::Msg;
use crate::win::{fail, qpc_now, qpc_to_100ns, wide};

const MIX_WINDOW_100NS: i64 = 250_000;
const SOLO_FLUSH_100NS: i64 = 400_000;
const MAX_AUDIO_QUEUE_PACKETS: usize = 64;
const MAX_IN_FLIGHT_AUDIO: usize = 64;

pub struct AudioOptions {
    pub system: bool,
    pub microphone: bool,
    /// 麦克风设备 ID，空串表示系统默认录音设备。
    pub mic_device: String,
}

#[derive(Clone, Debug)]
pub struct MicDevice {
    pub id: String,
    pub name: String,
}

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

/// 列出正在工作的录音设备。设置界面和麦克风采集都用它。
pub fn microphones() -> Vec<MicDevice> {
    unsafe {
        let result = enumerate_microphones();
        result.unwrap_or_default()
    }
}

unsafe fn enumerate_microphones() -> Result<Vec<MicDevice>> {
    let enumerator: IMMDeviceEnumerator =
        CoCreateInstance(&MMDeviceEnumerator, None::<&IUnknown>, CLSCTX_ALL).map_err(fail("创建音频设备枚举器"))?;
    let collection: IMMDeviceCollection = enumerator
        .EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)
        .map_err(fail("枚举录音设备"))?;
    let count = collection.GetCount().map_err(fail("读取录音设备数量"))?;
    let mut out = Vec::new();
    for index in 0..count {
        let Ok(device) = collection.Item(index) else {
            continue;
        };
        let id = match device.GetId() {
            Ok(id) => {
                let text = id.to_string().unwrap_or_default();
                CoTaskMemFree(Some(id.0 as *const c_void));
                text
            }
            Err(_) => continue,
        };
        let name = device_friendly_name(&device).unwrap_or_else(|| format!("录音设备 {}", index + 1));
        out.push(MicDevice { id, name });
    }
    Ok(out)
}

unsafe fn device_friendly_name(device: &IMMDevice) -> Option<String> {
    let store = device.OpenPropertyStore(STGM_READ).ok()?;
    let value = store.GetValue(&PKEY_Device_FriendlyName).ok()?;
    let text = propvariant_string(&value);
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

unsafe fn propvariant_string(value: &windows::Win32::System::Com::StructuredStorage::PROPVARIANT) -> String {
    let inner = &value.Anonymous.Anonymous;
    if inner.vt.0 == 31 {
        // VT_LPWSTR
        let ptr: PWSTR = inner.Anonymous.pwszVal;
        if !ptr.0.is_null() {
            return ptr.to_string().unwrap_or_default();
        }
    }
    String::new()
}

struct Source {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    format: SourceFormat,
    converter: Converter,
}

impl Source {
    unsafe fn open_system(enumerator: &IMMDeviceEnumerator) -> Result<Self> {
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
        Ok(Self {
            client,
            capture,
            format,
            converter: Converter::new(format),
        })
    }

    unsafe fn open_microphone(enumerator: &IMMDeviceEnumerator, device_id: &str) -> Result<Self> {
        let device = if device_id.is_empty() {
            enumerator.GetDefaultAudioEndpoint(eCapture, eConsole).map_err(fail("读取默认麦克风"))?
        } else {
            let wide_id = wide(device_id);
            enumerator.GetDevice(PCWSTR(wide_id.as_ptr())).map_err(fail("打开指定麦克风"))?
        };
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(fail("激活麦克风客户端"))?;
        let mut wanted = WAVEFORMATEX {
            wFormatTag: 1, // PCM
            nChannels: AUDIO_CHANNELS as u16,
            nSamplesPerSec: AUDIO_RATE,
            wBitsPerSample: 16,
            nBlockAlign: (AUDIO_CHANNELS * 2) as u16,
            nAvgBytesPerSec: AUDIO_RATE * AUDIO_CHANNELS * 2,
            cbSize: 0,
        };
        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                10_000_000,
                0,
                &mut wanted,
                None,
            )
            .map_err(fail("初始化麦克风采集"))?;
        let format = SourceFormat { channels: 2, rate: AUDIO_RATE, block_align: 4, bits: 16, float: false };
        let capture: IAudioCaptureClient = client.GetService().map_err(fail("读取麦克风采集客户端"))?;
        client.Start().map_err(fail("启动麦克风采集"))?;
        let name = device_friendly_name(&device).unwrap_or_else(|| "默认麦克风".to_string());
        log::info(format!("麦克风采集已启动：{name}"));
        Ok(Self {
            client,
            capture,
            format,
            converter: Converter::new(format),
        })
    }

    /// 把当前缓冲里的包全部取出来。暂停时只取走并丢弃，不让缓冲堆旧数据。
    fn poll(&mut self, out: &mut VecDeque<AudioPacket>, paused: bool) -> Result<()> {
        unsafe {
            for _ in 0..16 {
                let available = self.capture.GetNextPacketSize().map_err(fail("读取音频包大小"))?;
                if available == 0 {
                    break;
                }
                let mut data: *mut u8 = null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                let mut qpc = 0u64;
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut qpc))
                    .map_err(fail("读取音频包"))?;
                let silent = flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
                let byte_len = frames as usize * self.format.block_align;
                let pcm = if silent || data.is_null() || byte_len == 0 {
                    self.converter.silence(frames as usize)
                } else {
                    self.converter.convert(std::slice::from_raw_parts(data, byte_len), frames as usize)
                };
                self.capture.ReleaseBuffer(frames).map_err(fail("归还音频包"))?;
                if paused || pcm.is_empty() {
                    continue;
                }
                out.push_back(AudioPacket { time_100ns: qpc_to_100ns(qpc as i64), pcm });
            }
        }
        Ok(())
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

/// 起一个线程采声音。系统声音和麦克风按开关分别启动，一个失败不影响另一个。
/// 若传入 `pre_audio_wait`，在打开 WASAPI 采集前先等待开始提示音播完，不阻塞视频采集启动。
pub fn spawn(
    sender: Sender<Msg>,
    in_flight: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    options: AudioOptions,
    pre_audio_wait: Option<JoinHandle<()>>,
) -> Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("recframe-audio".to_string())
        .spawn(move || {
            if let Some(handle) = pre_audio_wait {
                let _ = handle.join();
            }
            if stop.load(Ordering::Relaxed) {
                return;
            }
            if let Err(err) = capture(&sender, &in_flight, &stop, &paused, &options) {
                log::error(format!("声音采集失败：{err}"));
            }
        })
        .map_err(|err| Error::message("创建音频线程", err.to_string()))
}

fn capture(
    sender: &Sender<Msg>,
    in_flight: &AtomicUsize,
    stop: &AtomicBool,
    paused: &AtomicBool,
    options: &AudioOptions,
) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().map_err(fail("初始化音频线程 COM"))?;
    let result = unsafe { capture_loop(sender, in_flight, stop, paused, options) };
    unsafe { CoUninitialize() };
    result
}

unsafe fn capture_loop(
    sender: &Sender<Msg>,
    in_flight: &AtomicUsize,
    stop: &AtomicBool,
    paused: &AtomicBool,
    options: &AudioOptions,
) -> Result<()> {
    let enumerator: IMMDeviceEnumerator =
        CoCreateInstance(&MMDeviceEnumerator, None::<&IUnknown>, CLSCTX_ALL).map_err(fail("创建音频设备枚举器"))?;
    let mut system = if options.system {
        match Source::open_system(&enumerator) {
            Ok(source) => Some(source),
            Err(err) => {
                log::error(format!("系统声音采集失败，本次不录系统声音：{err}"));
                None
            }
        }
    } else {
        None
    };
    let mut microphone = if options.microphone {
        match Source::open_microphone(&enumerator, &options.mic_device) {
            Ok(source) => Some(source),
            Err(err) => {
                log::error(format!("麦克风采集失败，本次不录麦克风：{err}"));
                None
            }
        }
    } else {
        None
    };
    if system.is_none() && microphone.is_none() {
        log::error("没有可用的声音来源，本次录制只有画面");
        return Ok(());
    }

    let mut system_queue: VecDeque<AudioPacket> = VecDeque::new();
    let mut mic_queue: VecDeque<AudioPacket> = VecDeque::new();
    let mut dropped = 0u64;

    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let is_paused = paused.load(Ordering::Relaxed);
        if let Some(source) = system.as_mut() {
            if let Err(err) = source.poll(&mut system_queue, is_paused) {
                log::error(format!("系统声音采集中断：{err}"));
                system = None;
            }
        }
        if let Some(source) = microphone.as_mut() {
            if let Err(err) = source.poll(&mut mic_queue, is_paused) {
                log::error(format!("麦克风采集中断：{err}"));
                microphone = None;
            }
        }
        if is_paused {
            system_queue.clear();
            mic_queue.clear();
            thread::sleep(Duration::from_millis(5));
            continue;
        }

        let has_system = system.is_some();
        let has_mic = microphone.is_some();
        let mut outgoing: Vec<AudioPacket> = Vec::new();
        match (has_system, has_mic) {
            (true, true) => {
                drain_mixed(&mut system_queue, &mut mic_queue, qpc_to_100ns(qpc_now()), &mut outgoing);
            }
            (true, false) => {
                while let Some(packet) = system_queue.pop_front() {
                    outgoing.push(packet);
                }
            }
            (false, true) => {
                while let Some(packet) = mic_queue.pop_front() {
                    outgoing.push(packet);
                }
            }
            (false, false) => {
                log::error("声音来源都中断了，后面的录制没有声音");
                break;
            }
        }
        for packet in outgoing {
            if in_flight.load(Ordering::Relaxed) >= MAX_IN_FLIGHT_AUDIO {
                dropped += 1;
                if dropped == 1 {
                    log::error("音频包来不及处理，开始丢弃");
                }
                continue;
            }
            in_flight.fetch_add(1, Ordering::Relaxed);
            if sender.send(Msg::Audio(packet)).is_err() {
                in_flight.fetch_sub(1, Ordering::Relaxed);
                dropped += 1;
                if dropped == 1 {
                    log::error("音频包来不及处理，开始丢弃");
                }
            }
        }
        thread::sleep(Duration::from_millis(4));
    }
    let _ = sender;
    Ok(())
}

/// 双路混音调度：当一路静音短暂不吐包时，另一路超过 40ms 或队列超 4 包即先独立写出，避免阻塞堆积。
pub(crate) fn drain_mixed(
    system_queue: &mut VecDeque<AudioPacket>,
    mic_queue: &mut VecDeque<AudioPacket>,
    now_100ns: i64,
    out: &mut Vec<AudioPacket>,
) {
    while system_queue.len() > MAX_AUDIO_QUEUE_PACKETS {
        let _ = system_queue.pop_front();
    }
    while mic_queue.len() > MAX_AUDIO_QUEUE_PACKETS {
        let _ = mic_queue.pop_front();
    }

    loop {
        match (system_queue.front(), mic_queue.front()) {
            (Some(a), Some(b)) => {
                if (a.time_100ns - b.time_100ns).abs() <= MIX_WINDOW_100NS {
                    let a = system_queue.pop_front().unwrap();
                    let b = mic_queue.pop_front().unwrap();
                    out.push(mix_packets(a, b));
                } else if a.time_100ns < b.time_100ns {
                    out.push(system_queue.pop_front().unwrap());
                } else {
                    out.push(mic_queue.pop_front().unwrap());
                }
            }
            (Some(a), None) => {
                if now_100ns - a.time_100ns >= SOLO_FLUSH_100NS || system_queue.len() > 4 {
                    out.push(system_queue.pop_front().unwrap());
                } else {
                    break;
                }
            }
            (None, Some(b)) => {
                if now_100ns - b.time_100ns >= SOLO_FLUSH_100NS || mic_queue.len() > 4 {
                    out.push(mic_queue.pop_front().unwrap());
                } else {
                    break;
                }
            }
            (None, None) => break,
        }
    }
}

/// 把系统声音和麦克风两路对齐混合，长度取较长的一路，短的一路补零。
fn mix_packets(a: AudioPacket, b: AudioPacket) -> AudioPacket {
    let time = a.time_100ns.min(b.time_100ns);
    let frames_a = a.pcm.len() / AUDIO_CHANNELS as usize;
    let frames_b = b.pcm.len() / AUDIO_CHANNELS as usize;
    let frames = frames_a.max(frames_b);
    let mut pcm = vec![0i16; frames * AUDIO_CHANNELS as usize];
    for (index, slot) in pcm.iter_mut().enumerate() {
        let left = a.pcm.get(index).copied().unwrap_or(0) as i32;
        let right = b.pcm.get(index).copied().unwrap_or(0) as i32;
        *slot = (left + right).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    }
    AudioPacket { time_100ns: time, pcm }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drain_mixed_flushes_mic_when_system_silent() {
        let mut sys = VecDeque::new();
        let mut mic = VecDeque::new();
        mic.push_back(AudioPacket { time_100ns: 1_000_000, pcm: vec![100, -100] });
        let mut out = Vec::new();
        // 未超过 40ms 先等待
        drain_mixed(&mut sys, &mut mic, 1_100_000, &mut out);
        assert!(out.is_empty());
        assert_eq!(mic.len(), 1);
        // 超过 40ms 自动单路写出，不阻塞堆积
        drain_mixed(&mut sys, &mut mic, 1_500_000, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].pcm, vec![100, -100]);
        assert!(mic.is_empty());
    }

    #[test]
    fn drain_mixed_aligns_concurrent_packets() {
        let mut sys = VecDeque::new();
        let mut mic = VecDeque::new();
        sys.push_back(AudioPacket { time_100ns: 1_000_000, pcm: vec![1000, -1000] });
        mic.push_back(AudioPacket { time_100ns: 1_100_000, pcm: vec![500, 500] });
        let mut out = Vec::new();
        drain_mixed(&mut sys, &mut mic, 1_200_000, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].time_100ns, 1_000_000);
        assert_eq!(out[0].pcm, vec![1500, -500]);
        assert!(sys.is_empty() && mic.is_empty());
    }
}
