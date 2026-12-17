//! 一次录制的全部线程：帧回调、音频线程和写入线程。

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use chrono::Local;
use recframe_core::error::{Error, Result};
use recframe_core::log;
use recframe_core::naming;
use recframe_core::settings::Settings;
use windows::Win32::Media::MediaFoundation::IMFSample;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

use crate::audio::{self, AudioPacket};
use crate::capture::{self, CaptureSession, FrameSink, GraphicsDevice};
use crate::encoder::{Encoder, EncoderRequest, SampleSource, AUDIO_CHANNELS, AUDIO_RATE};
use crate::win::{fail, monitor_under_cursor, qpc_now, qpc_to_100ns, Threaded};

pub enum Msg {
    /// 一帧画面和它在系统时钟上的位置（100 纳秒）。
    Video(Threaded<IMFSample>, i64),
    Audio(AudioPacket),
    Stop,
}

/// 音频比画面晚 50 毫秒才写，保证同一时刻的音频包已经到齐。
const AUDIO_GUARD: i64 = 500_000;
/// 没有新画面时，每隔这么久把已到的音频写出去。
const IDLE_FLUSH: Duration = Duration::from_millis(100);
/// 两条音频包之间小于这个间隔就不补静音。
const MIN_SILENCE: i64 = 100_000;
/// 通道深度。小于分配器的样本上限，回调不会因为申请样本被卡住。
const CHANNEL_DEPTH: usize = 16;

#[derive(Debug)]
pub struct RecordingSummary {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub video_frames: u64,
    pub dropped_frames: u64,
    pub frame_errors: u64,
    pub audio_packets: u64,
    pub audio_missing: bool,
    pub seconds: f64,
}

pub struct Recorder {
    stop: Arc<AtomicBool>,
    session: CaptureSession,
    sink: Arc<FrameSink>,
    audio: Option<JoinHandle<()>>,
    writer: Option<JoinHandle<Result<RecordingSummary>>>,
    sender: SyncSender<Msg>,
}

/// 开始录鼠标所在的显示器。
pub fn start(settings: &Settings) -> Result<Recorder> {
    let monitor = monitor_under_cursor()?;
    let device = GraphicsDevice::for_monitor(monitor)?;
    let item = capture::capture_item_for_monitor(monitor)?;
    let size = item.Size().map_err(fail("读取显示器尺寸"))?;
    if size.Width <= 0 || size.Height <= 0 {
        return Err(Error::message("读取显示器尺寸", "宽或高为 0"));
    }
    // H.264 要求宽高是偶数。
    let width = (size.Width as u32) & !1;
    let height = (size.Height as u32) & !1;

    std::fs::create_dir_all(&settings.output_dir)
        .map_err(|err| Error::message("创建输出文件夹", err.to_string()))?;
    let path = naming::unique_path(&settings.output_dir, Local::now());
    let fps = settings.fps.max(1);
    let with_audio = settings.record_system_audio;

    let (sender, receiver) = mpsc::sync_channel::<Msg>(CHANNEL_DEPTH);
    let (ready_sender, ready_receiver) = mpsc::channel::<Result<SampleSource>>();
    let request =
        EncoderRequest { path: path.clone(), device: Threaded(device.d3d.0.clone()), width, height, fps, audio: with_audio };
    let writer = thread::Builder::new()
        .name("recframe-writer".to_string())
        .spawn(move || run_writer(receiver, request, ready_sender))
        .map_err(|err| Error::message("创建写入线程", err.to_string()))?;

    let source = match ready_receiver.recv() {
        Ok(Ok(source)) => source,
        Ok(Err(err)) => {
            let _ = writer.join();
            return Err(err);
        }
        Err(_) => {
            let _ = writer.join();
            return Err(Error::message("启动录制", "写入线程没有回应"));
        }
    };

    let stop = Arc::new(AtomicBool::new(false));
    let audio = if with_audio { Some(audio::spawn(sender.clone(), stop.clone())?) } else { None };
    let sink = FrameSink::new(device.context.0.clone(), source, sender.clone());
    let session = match CaptureSession::start(&device, &item, width, height, sink.clone()) {
        Ok(session) => session,
        Err(err) => {
            stop.store(true, Ordering::Relaxed);
            if let Some(handle) = audio {
                let _ = handle.join();
            }
            let _ = sender.send(Msg::Stop);
            let _ = writer.join();
            return Err(err);
        }
    };
    log::info(format!("开始录制 {width}x{height}，{fps} FPS，输出 {}", path.display()));
    Ok(Recorder { stop, session, sink, audio, writer: Some(writer), sender })
}

impl Recorder {
    /// 结束录制并收尾文件。
    pub fn stop(mut self) -> Result<RecordingSummary> {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.audio.take() {
            let _ = handle.join();
        }
        self.session.stop();
        let _ = self.sender.send(Msg::Stop);
        let counters = self.sink.counters();
        let joined = match self.writer.take() {
            Some(writer) => writer.join(),
            None => return Err(Error::message("停止录制", "写入线程不存在")),
        };
        let mut summary = match joined {
            Ok(Ok(summary)) => summary,
            Ok(Err(err)) => return Err(err),
            Err(_) => return Err(Error::message("停止录制", "写入线程异常退出")),
        };
        summary.dropped_frames = counters.dropped;
        summary.frame_errors = counters.errors;
        log::info(format!(
            "录制结束：{}，{} 帧，丢弃 {} 帧，音频包 {} 个，时长 {:.2} 秒",
            summary.path.display(),
            summary.video_frames,
            summary.dropped_frames,
            summary.audio_packets,
            summary.seconds
        ));
        Ok(summary)
    }
}

/// 录固定秒数后收尾，用于本机验收。
pub fn record_once(settings: &Settings, seconds: u64) -> Result<RecordingSummary> {
    let recorder = start(settings)?;
    thread::sleep(Duration::from_secs(seconds));
    recorder.stop()
}

fn run_writer(
    receiver: Receiver<Msg>,
    request: EncoderRequest,
    ready: mpsc::Sender<Result<SampleSource>>,
) -> Result<RecordingSummary> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().map_err(fail("初始化写入线程 COM"))?;
    let path = request.path.clone();
    let result = write_session(receiver, request, ready);
    unsafe { CoUninitialize() };
    if result.is_err() {
        let _ = std::fs::remove_file(&path);
    }
    result
}

fn write_session(
    receiver: Receiver<Msg>,
    request: EncoderRequest,
    ready: mpsc::Sender<Result<SampleSource>>,
) -> Result<RecordingSummary> {
    let width = request.width;
    let height = request.height;
    let path = request.path.clone();
    let (encoder, source) = Encoder::create(request)?;
    let mut writer = Writer {
        encoder,
        origin: None,
        last_video: 0,
        video_frames: 0,
        audio: AudioTrack { frames: 0, packets: 0, pending: VecDeque::new() },
        path,
    };
    let _ = ready.send(Ok(source));

    let mut stopping = false;
    loop {
        if stopping {
            match receiver.try_recv() {
                Ok(message) => writer.handle(message)?,
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
            continue;
        }
        match receiver.recv_timeout(IDLE_FLUSH) {
            Ok(message) => {
                if matches!(message, Msg::Stop) {
                    stopping = true;
                }
                writer.handle(message)?;
            }
            Err(RecvTimeoutError::Timeout) => {
                if writer.encoder.has_audio() {
                    if let Some(origin) = writer.origin {
                        let now = qpc_to_100ns(qpc_now()) - origin;
                        writer.advance_audio(now - AUDIO_GUARD)?;
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => stopping = true,
        }
    }

    if writer.encoder.has_audio() && writer.origin.is_some() {
        writer.advance_audio(writer.last_video)?;
    }
    let video_frames = writer.video_frames;
    let audio_packets = writer.audio.packets;
    let audio_missing = !writer.encoder.has_audio() || audio_packets == 0;
    let seconds = writer.last_video as f64 / 10_000_000.0;
    let path = writer.path.clone();
    writer.encoder.finish()?;
    if video_frames == 0 {
        let _ = std::fs::remove_file(&path);
        return Err(Error::message("录制", "没有采到任何画面"));
    }
    Ok(RecordingSummary {
        path,
        width,
        height,
        video_frames,
        dropped_frames: 0,
        frame_errors: 0,
        audio_packets,
        audio_missing,
        seconds,
    })
}

struct AudioTrack {
    /// 已写进音轨的采样帧数（每帧两个声道）。
    frames: u64,
    packets: u64,
    pending: VecDeque<AudioPacket>,
}

impl AudioTrack {
    /// 音轨已经写到的相对时间（100 纳秒）。
    fn cursor(&self) -> i64 {
        (self.frames as i64 * 10_000_000) / AUDIO_RATE as i64
    }
}

struct Writer {
    encoder: Encoder,
    /// 第一帧画面的时间，音视频都以它为 0 点。
    origin: Option<i64>,
    last_video: i64,
    video_frames: u64,
    audio: AudioTrack,
    path: PathBuf,
}

impl Writer {
    fn handle(&mut self, message: Msg) -> Result<()> {
        match message {
            Msg::Video(sample, time) => {
                let origin = *self.origin.get_or_insert(time);
                let relative = time - origin;
                if relative < self.last_video {
                    return Ok(());
                }
                if self.encoder.has_audio() {
                    self.advance_audio(relative - AUDIO_GUARD)?;
                }
                if let Err(err) = self.encoder.write_video(&sample.0, relative) {
                    log::error(format!(
                        "写入第 {} 帧失败（本帧 {}，上一帧 {}）",
                        self.video_frames + 1,
                        relative,
                        self.last_video
                    ));
                    return Err(err);
                }
                self.last_video = relative;
                self.video_frames += 1;
            }
            Msg::Audio(packet) => {
                if self.encoder.has_audio() {
                    self.audio.pending.push_back(packet);
                }
            }
            Msg::Stop => {}
        }
        Ok(())
    }

    /// 把 `limit` 之前的音频写进音轨，中间没有包的地方补静音。
    fn advance_audio(&mut self, limit: i64) -> Result<()> {
        let Some(origin) = self.origin else {
            return Ok(());
        };
        while let Some(start) = self.audio.pending.front().map(|packet| packet.time_100ns - origin) {
            if start >= limit {
                break;
            }
            let Some(packet) = self.audio.pending.pop_front() else {
                break;
            };
            let cursor = self.audio.cursor();
            if start < cursor {
                // 这段已经补过静音，丢掉重叠的部分。
                let overlap = cursor - start;
                let skip = ((overlap * AUDIO_RATE as i64 + 9_999_999) / 10_000_000) as usize;
                if skip * AUDIO_CHANNELS as usize >= packet.pcm.len() {
                    continue;
                }
                self.write_pcm(&packet.pcm[skip * AUDIO_CHANNELS as usize..])?;
            } else {
                if start - cursor >= MIN_SILENCE {
                    self.write_silence(start - cursor)?;
                }
                self.write_pcm(&packet.pcm)?;
            }
            self.audio.packets += 1;
        }
        let gap = limit - self.audio.cursor();
        if gap >= MIN_SILENCE {
            self.write_silence(gap)?;
        }
        Ok(())
    }

    fn write_silence(&mut self, duration: i64) -> Result<()> {
        let frames = (duration * AUDIO_RATE as i64 / 10_000_000) as usize;
        if frames == 0 {
            return Ok(());
        }
        self.write_pcm(&vec![0i16; frames * AUDIO_CHANNELS as usize])
    }

    fn write_pcm(&mut self, pcm: &[i16]) -> Result<()> {
        let frames = pcm.len() / AUDIO_CHANNELS as usize;
        if frames == 0 {
            return Ok(());
        }
        let start = self.audio.cursor();
        let duration = (frames as i64 * 10_000_000) / AUDIO_RATE as i64;
        let mut bytes = Vec::with_capacity(pcm.len() * 2);
        for sample in pcm {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        self.encoder.write_audio(&bytes, start, duration)?;
        self.audio.frames += frames as u64;
        Ok(())
    }
}