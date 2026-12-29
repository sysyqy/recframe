//! 一次录制的全部线程：帧回调、音频线程和写入线程；支持暂停与继续、磁盘检查、恢复标记与内存修剪。

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use recframe_core::error::{Error, Result};
use recframe_core::log;
use recframe_core::naming;
use recframe_core::settings::{output_size, Settings, TargetMode};
use windows::Win32::Foundation::RECT;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

use crate::audio::{self, AudioOptions, AudioPacket};
use crate::capture::{self, CaptureSession, FrameSink, GraphicsDevice, SampleSlot, SampleSource};
use crate::diagnostics;
use crate::encoder::{Encoder, EncoderRequest, AUDIO_CHANNELS, AUDIO_RATE};
use crate::targets::{self, ResolvedTarget, TargetChoice};
use crate::win::{fail, qpc_now, qpc_to_100ns, Threaded};

pub enum Msg {
    /// 一帧画面样本槽位、时间零点（QPC 100ns）、严格单调相对 PTS（100ns）和精确帧时长（100ns）。
    Video(Threaded<SampleSlot>, i64, i64, i64),
    /// 一段 PCM 和它在系统时钟上的位置（100 纳秒）。
    Audio(AudioPacket),
    Pause,
    Resume,
    Stop,
}

/// 音频比画面晚 50 毫秒才写，保证同一时刻的音频包已经到齐。
const AUDIO_GUARD: i64 = 500_000;
/// 没有新画面时，每隔这么久把已到的音频写出去。
const IDLE_FLUSH: Duration = Duration::from_millis(100);
/// 两条音频包之间小于这个间隔就不补静音。
const MIN_SILENCE: i64 = 100_000;
/// 通道深度收紧至 6，降低录制峰值显存占用并保留足够异步编码缓冲。
const CHANNEL_DEPTH: usize = 6;
/// 剩余磁盘低于这个值时提前收尾，尽量保证文件能正常写完。
const MIN_FREE_BYTES: u64 = 64 * 1024 * 1024;
/// 每录制这么久看一眼磁盘剩余空间。
const DISK_CHECK_INTERVAL: Duration = Duration::from_millis(1000);

#[derive(Clone, Debug)]
pub struct RecordingSummary {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub requested_fps: u32,
    pub actual_fps: f64,
    pub monitor_hz: u32,
    pub video_frames: u64,
    pub duplicated_frames: u64,
    pub dropped_frames: u64,
    pub frame_errors: u64,
    pub audio_packets: u64,
    pub audio_missing: bool,
    pub seconds: f64,
    pub bytes: u64,
    pub warnings: Vec<String>,
    /// 修剪工作集前后的占用（MB），只有设置了修剪并且录制正常结束才有。
    pub trimmed: Option<(f64, f64)>,
    pub target_title: String,
}

pub struct OutputPlan {
    pub dir: PathBuf,
    /// 默认目录不可写、改用备用目录时的说明。
    pub warning: Option<String>,
}

/// 检查目录能不能创建文件。设置界面也用它提示用户。
pub fn probe_writable(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).map_err(|err| Error::message("创建保存目录", format!("{}：{err}", dir.display())))?;
    let probe = dir.join(format!(".recframe-write-test-{}", std::process::id()));
    fs::write(&probe, b"ok").map_err(|err| Error::message("写入保存目录", format!("{}：{err}", dir.display())))?;
    let _ = fs::remove_file(&probe);
    Ok(())
}

/// 选一个真的能写的保存目录：设置的目录优先，默认目录不可写时退到 %LOCALAPPDATA%\RECFrame\Recording。
pub fn resolve_output_dir(settings: &Settings) -> Result<OutputPlan> {
    let configured = settings.output_dir.clone();
    match probe_writable(&configured) {
        Ok(()) => Ok(OutputPlan { dir: configured, warning: None }),
        Err(err) => {
            let default_dir = Settings::default().output_dir;
            if configured == default_dir {
                let fallback = Settings::fallback_output_dir();
                if probe_writable(&fallback).is_ok() {
                    let warning = format!(
                        "默认目录 {} 不可写（{err}），本次改用 {}",
                        configured.display(),
                        fallback.display()
                    );
                    log::error(warning.clone());
                    return Ok(OutputPlan { dir: fallback, warning: Some(warning) });
                }
            }
            Err(err)
        }
    }
}

/// 缓存目录里的“正在录制”标记。程序异常退出后会留下，下次启动据此提醒用户。
pub fn pending_recovery(cache_dir: &Path) -> Option<PathBuf> {
    let marker = cache_dir.join("current.recording");
    let text = fs::read_to_string(&marker).ok()?;
    let path = PathBuf::from(text.trim());
    if path.as_os_str().is_empty() {
        None
    } else {
        Some(path)
    }
}

pub fn clear_recovery_marker(cache_dir: &Path) {
    let _ = fs::remove_file(cache_dir.join("current.recording"));
}

/// 清理 Cache 目录内的临时文件（严格校验末级目录名为 Cache，且绝不触碰任何 .mp4）。
pub fn clean_cache_dir(cache_dir: &Path) -> Result<usize> {
    if cache_dir.file_name().and_then(|n| n.to_str()) != Some("Cache") {
        return Err(Error::message("清理缓存", "目录名称不是 Cache，已跳过"));
    }
    if !cache_dir.exists() {
        return Ok(0);
    }
    let mut removed = 0usize;
    let entries = fs::read_dir(cache_dir).map_err(|err| Error::message("读取缓存目录", err.to_string()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            continue;
        }
        let is_mp4 = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("mp4"))
            .unwrap_or(false);
        if is_mp4 {
            continue;
        }
        if fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

pub struct StartRequest<'a> {
    pub settings: &'a Settings,
    pub target: &'a ResolvedTarget,
    pub path: PathBuf,
    pub output_dir: PathBuf,
    pub warnings: Vec<String>,
    pub pre_audio_wait: Option<JoinHandle<()>>,
}

pub struct Recorder {
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    session: CaptureSession,
    sink: Option<Arc<FrameSink>>,
    camera: Option<crate::camera::CameraFeed>,
    audio: Option<JoinHandle<()>>,
    writer: Option<JoinHandle<Result<InnerSummary>>>,
    sender: Sender<Msg>,
    path: PathBuf,
    cache_dir: PathBuf,
    output_dir: PathBuf,
    trim_memory: bool,
    auto_clean_cache: bool,
    width: u32,
    height: u32,
    requested_fps: u32,
    monitor_hz: u32,
    target_rect: RECT,
    target_title: String,
    start_warnings: Vec<String>,
    _timer: TimerGuard,
}

/// 析构时把系统定时器精度恢复原样。
struct TimerGuard;

impl Drop for TimerGuard {
    fn drop(&mut self) {
        unsafe {
            windows::Win32::Media::timeEndPeriod(1);
        }
    }
}

struct InnerSummary {
    path: PathBuf,
    width: u32,
    height: u32,
    frame_written: u64,
    seconds: f64,
    audio_packets: u64,
    audio_missing: bool,
    warnings: Vec<String>,
}

impl Recorder {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn target_rect(&self) -> RECT {
        self.target_rect
    }

    /// 采集线程已经收到多少帧，用来等首帧真正到达后再重播展开动画。
    pub fn captured_frames(&self) -> u64 {
        self.sink.as_ref().map(|sink| sink.counters().frames).unwrap_or(0)
    }

    pub fn target_title(&self) -> &str {
        &self.target_title
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn requested_fps(&self) -> u32 {
        self.requested_fps
    }

    pub fn pause(&self) {
        if !self.paused.swap(true, Ordering::SeqCst) {
            let _ = self.sender.send(Msg::Pause);
            log::info("录制已暂停");
        }
    }

    pub fn resume(&self) {
        if self.paused.load(Ordering::SeqCst) {
            let _ = self.sender.send(Msg::Resume);
            self.paused.store(false, Ordering::SeqCst);
            log::info("录制继续");
        }
    }

    /// 结束录制并收尾文件。
    pub fn stop(mut self) -> Result<RecordingSummary> {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.audio.take() {
            let _ = handle.join();
        }
        self.session.stop();
        let mut counters = crate::capture::FrameCounters::default();
        if let Some(sink) = self.sink.take() {
            sink.close();
            counters = sink.counters();
            drop(sink);
        }
        if let Some(cam) = self.camera.take() {
            cam.stop();
        }
        let _ = self.sender.send(Msg::Stop);
        let joined = match self.writer.take() {
            Some(writer) => writer.join(),
            None => return Err(Error::message("停止录制", "写入线程不存在")),
        };
        let summary = match joined {
            Ok(Ok(summary)) => summary,
            Ok(Err(err)) => {
                diagnostics::log("recording-error", Some(&self.output_dir), &format!("{err}"));
                return Err(err);
            }
            Err(_) => return Err(Error::message("停止录制", "写入线程异常退出")),
        };
        // 起停太快只采到 0 或 1 帧：文件时长是 0，直接删掉，不把空 MP4 留在输出目录。
        if summary.frame_written < 2 || summary.seconds <= 0.0 {
            let _ = fs::remove_file(&summary.path);
            log::info(format!(
                "录像太短（{} 帧，{:.3} 秒），已删除空文件：{}",
                summary.frame_written,
                summary.seconds,
                summary.path.display()
            ));
            clear_recovery_marker(&self.cache_dir);
            return Err(Error::message("录制", "录像不足一帧，已忽略"));
        }
        let mut warnings = self.start_warnings.clone();
        warnings.extend(summary.warnings.clone());
        let requested = self.requested_fps.max(1);
        let actual_fps = if summary.seconds > 0.01 {
            summary.frame_written as f64 / summary.seconds
        } else {
            0.0
        };
        let early_stop = summary.warnings.iter().any(|w| w.contains("提前结束") || w.contains("已停止录制"));
        if counters.dropped > 0 && !early_stop {
            warnings.push(format!("有 {} 帧因为写入跟不上被丢弃", counters.dropped));
        }
        if counters.errors > 0 {
            warnings.push(format!("有 {} 帧处理失败", counters.errors));
        }
        if requested > self.monitor_hz.max(1) {
            warnings.push(format!(
                "请求 {requested} FPS，显示器刷新率是 {} Hz，实际写入约 {:.0} FPS",
                self.monitor_hz, actual_fps
            ));
        }
        let bytes = fs::metadata(&summary.path).map(|meta| meta.len()).unwrap_or(0);
        // 写入线程已 join；先释放发送端和已退出线程句柄，再做工作集修剪。设备、采集会话和样本槽在停止流程中已依次关闭并 drop。
        drop(self.sender);
        drop(self.audio.take());
        drop(self.writer.take());
        match diagnostics::compact_process_heaps() {
                Ok((before, after, largest_free)) => {
                    log::info(format!("已压缩进程堆：Private {before:.2} MB → {after:.2} MB，最大空闲块 {largest_free} B"));
                    diagnostics::log("heap-compact", Some(&self.output_dir), &format!("private {before:.2}MB -> {after:.2}MB largest_free={largest_free}B"));
                }
                Err(err) => {
                    warnings.push(format!("压缩进程堆失败：{err}"));
                    log::error(format!("压缩进程堆失败：{err}"));
                }
            }
        let mut trimmed = None;
        if self.trim_memory {
            match diagnostics::trim_own_working_set() {
                Ok((before, after)) => {
                    trimmed = Some((before, after));
                    log::info(format!("已修剪 RECFrame 自身闲置内存：工作集 {before:.1} MB → {after:.1} MB"));
                    diagnostics::log("trim", Some(&self.output_dir), &format!("ws {before:.1}MB -> {after:.1}MB"));
                }
                Err(err) => {
                    warnings.push(format!("修剪闲置内存失败：{err}"));
                    log::error(format!("修剪闲置内存失败：{err}"));
                }
            }
        }
        // 成片已经收尾：按设置清理 Cache 临时文件或仅清恢复标记，不碰录像文件。
        if self.auto_clean_cache {
            if let Ok(removed) = clean_cache_dir(&self.cache_dir) {
                if removed > 0 {
                    log::info(format!("已清理临时缓存：{removed} 个文件"));
                }
            }
        } else {
            clear_recovery_marker(&self.cache_dir);
        }
        let summary_out = RecordingSummary {
            path: summary.path,
            width: summary.width,
            height: summary.height,
            requested_fps: requested,
            actual_fps,
            monitor_hz: self.monitor_hz,
            video_frames: summary.frame_written,
            duplicated_frames: counters.duplicated,
            dropped_frames: counters.dropped,
            frame_errors: counters.errors,
            audio_packets: summary.audio_packets,
            audio_missing: summary.audio_missing,
            seconds: summary.seconds,
            bytes,
            warnings,
            trimmed,
            target_title: self.target_title,
        };
        log::info(format!(
            "录制结束：{}，{}×{}，请求 {} FPS，实际约 {:.1} FPS，{} 帧（其中补帧 {}），丢弃 {} 帧，音频包 {} 个，{:.2} 秒，{:.2} MB，目标：{}",
            summary_out.path.display(),
            summary_out.width,
            summary_out.height,
            summary_out.requested_fps,
            summary_out.actual_fps,
            summary_out.video_frames,
            summary_out.duplicated_frames,
            summary_out.dropped_frames,
            summary_out.audio_packets,
            summary_out.seconds,
            summary_out.bytes as f64 / (1024.0 * 1024.0),
            summary_out.target_title
        ));
        for warning in &summary_out.warnings {
            log::info(format!("录制提示：{warning}"));
        }
        diagnostics::log(
            "recording-stop",
            Some(&self.output_dir),
            &format!(
                "frames={} fps={:.1} dropped={} errors={} seconds={:.2} bytes={} warnings={}",
                summary_out.video_frames,
                summary_out.actual_fps,
                summary_out.dropped_frames,
                summary_out.frame_errors,
                summary_out.seconds,
                summary_out.bytes,
                summary_out.warnings.len()
            ),
        );
        Ok(summary_out)
    }
}

/// 开始录制一个已经解析好的目标。
pub fn start(request: StartRequest) -> Result<Recorder> {
    // 把系统定时器精度提到 1 毫秒，补帧与音频轮询的节拍才够准。
    unsafe {
        windows::Win32::Media::timeBeginPeriod(1);
    }
    let result = start_inner(request);
    if result.is_err() {
        unsafe {
            windows::Win32::Media::timeEndPeriod(1);
        }
    }
    result
}

fn start_inner(request: StartRequest) -> Result<Recorder> {
    let t_start = Instant::now();
    let settings = request.settings;
    let target = request.target;
    let item = capture::create_item(target)?;
    let rect_w = (item.source_rect.right - item.source_rect.left).max(2) as u32;
    let rect_h = (item.source_rect.bottom - item.source_rect.top).max(2) as u32;
    let (width, height) = output_size(rect_w, rect_h, settings.resolution);
    let monitor_hz = target.refresh_hz.max(1);
    let fps = settings.fps.requested(monitor_hz).clamp(1, 360);
    let hmon = target.hmon.ok_or_else(|| Error::message("开始录制", "目标缺少显示器"))?;
    let device = GraphicsDevice::for_monitor(hmon)?;
    let t_dev = t_start.elapsed().as_millis();

    fs::create_dir_all(&request.output_dir)
        .map_err(|err| Error::message("创建保存目录", format!("{}：{err}", request.output_dir.display())))?;
    let cache_dir = request.output_dir.join("Cache");
    let _ = fs::create_dir_all(&cache_dir);
    let _ = fs::write(cache_dir.join("current.recording"), request.path.to_string_lossy().as_bytes());

    let bitrate_bps = settings.bitrate.target_bps_for(settings.codec, width, height, fps);
    let quality_vbr = settings.bitrate.is_quality_vbr();
    let mut source = SampleSource::new(&device, item.frame_width, item.frame_height, item.source_rect, width, height, fps)?;
    let camera_feed = if settings.camera_enabled {
        let feed = crate::camera::CameraFeed::start(settings.camera_device.clone(), settings.camera_mirror);
        source.enable_camera_pip(feed.shared_frame(), settings.clone());
        Some(feed)
    } else {
        None
    };
    let (mut sender, mut receiver) = mpsc::channel::<Msg>();
    let (ready_sender, ready_receiver) = mpsc::sync_channel::<Result<()>>(1);
    let mut in_flight_video = Arc::new(AtomicUsize::new(0));
    let mut in_flight_audio = Arc::new(AtomicUsize::new(0));
    let encoder_request = EncoderRequest {
        path: request.path.clone(),
        device: Threaded(device.d3d.0.clone()),
        width,
        height,
        fps,
        codec: settings.codec,
        quality_vbr,
        bitrate_bps,
        input_nv12: source.nv12,
        audio: settings.record_system_audio || settings.record_microphone,
    };
    let writer_output_dir = request.output_dir.clone();
    let w_video = in_flight_video.clone();
    let w_audio = in_flight_audio.clone();
    let mut writer = thread::Builder::new()
        .name("recframe-writer".to_string())
        .spawn(move || run_writer(receiver, encoder_request, ready_sender, writer_output_dir, w_video, w_audio))
        .map_err(|err| Error::message("创建写入线程", err.to_string()))?;

    match ready_receiver.recv() {
        Ok(Ok(())) => {}
        Ok(Err(err)) => {
            let _ = writer.join();
            if source.nv12 {
                log::info(format!("NV12 编码器就绪失败，回退 RGB32：{err}"));
                source = SampleSource::new_with_format(
                    &device,
                    item.frame_width,
                    item.frame_height,
                    item.source_rect,
                    width,
                    height,
                    fps,
                    false,
                )?;
                if let Some(cam) = camera_feed.as_ref() {
                    source.enable_camera_pip(cam.shared_frame(), settings.clone());
                }
                let pair = mpsc::channel::<Msg>();
                sender = pair.0;
                receiver = pair.1;
                in_flight_video = Arc::new(AtomicUsize::new(0));
                in_flight_audio = Arc::new(AtomicUsize::new(0));
                let (rs2, rr2) = mpsc::sync_channel::<Result<()>>(1);
                let req2 = EncoderRequest {
                    path: request.path.clone(),
                    device: Threaded(device.d3d.0.clone()),
                    width,
                    height,
                    fps,
                    codec: settings.codec,
                    quality_vbr,
                    bitrate_bps,
                    input_nv12: false,
                    audio: settings.record_system_audio || settings.record_microphone,
                };
                let wod2 = request.output_dir.clone();
                let wv2 = in_flight_video.clone();
                let wa2 = in_flight_audio.clone();
                writer = thread::Builder::new()
                    .name("recframe-writer".to_string())
                    .spawn(move || run_writer(receiver, req2, rs2, wod2, wv2, wa2))
                    .map_err(|e| Error::message("创建写入线程", e.to_string()))?;
                match rr2.recv() {
                    Ok(Ok(())) => {}
                    Ok(Err(e2)) => {
                        let _ = writer.join();
                        clear_recovery_marker(&cache_dir);
                        return Err(e2);
                    }
                    Err(_) => {
                        let _ = writer.join();
                        clear_recovery_marker(&cache_dir);
                        return Err(Error::message("启动录制", "写入线程没有回应"));
                    }
                }
            } else {
                clear_recovery_marker(&cache_dir);
                return Err(err);
            }
        }
        Err(_) => {
            let _ = writer.join();
            clear_recovery_marker(&cache_dir);
            return Err(Error::message("启动录制", "写入线程没有回应"));
        }
    }

    let t_enc = t_start.elapsed().as_millis();
    // 把提示音等待交给音频线程内部执行，不阻塞视频采集和编码器立刻开录。
    let stop = Arc::new(AtomicBool::new(false));
    let paused = Arc::new(AtomicBool::new(false));
    let with_audio = settings.record_system_audio || settings.record_microphone;
    let audio = if with_audio {
        let options = AudioOptions {
            system: settings.record_system_audio,
            microphone: settings.record_microphone,
            mic_device: settings.mic_device.clone(),
        };
        match audio::spawn(sender.clone(), in_flight_audio, stop.clone(), paused.clone(), options, request.pre_audio_wait) {
            Ok(handle) => Some(handle),
            Err(err) => {
                log::error(format!("创建音频线程失败：{err}"));
                None
            }
        }
    } else {
        None
    };
    let pixel_fmt = if source.nv12 { "NV12" } else { "RGB32" };
    let sink = FrameSink::new(
        device.d3d.0.clone(),
        device.context.0.clone(),
        source,
        sender.clone(),
        in_flight_video,
        CHANNEL_DEPTH,
        paused.clone(),
        fps,
    );
    let session = match CaptureSession::start(
        &device,
        &item.item,
        item.frame_width,
        item.frame_height,
        settings.record_cursor,
        sink.clone(),
    ) {
        Ok(session) => session,
        Err(err) => {
            stop.store(true, Ordering::Relaxed);
            if let Some(handle) = audio {
                let _ = handle.join();
            }
            let _ = sender.send(Msg::Stop);
            let _ = writer.join();
            clear_recovery_marker(&cache_dir);
            return Err(err);
        }
    };
    let rate_desc = if quality_vbr {
        format!("智能画质（目标 {:.1} Mbps）", bitrate_bps as f64 / 1_000_000.0)
    } else {
        format!("{:.1} Mbps", bitrate_bps as f64 / 1_000_000.0)
    };
    let t_cap = t_start.elapsed().as_millis();
    log::info(format!(
        "开始录制：{}，采集 {}×{}，输出 {}×{}，请求 {} FPS（显示器 {} Hz），{}，{}，码率 {}，光标{}，启动分段 设备={}ms 编码器={}ms 采集={}ms，输出 {}",
        target.title,
        item.frame_width,
        item.frame_height,
        width,
        height,
        fps,
        monitor_hz,
        pixel_fmt,
        settings.codec.describe(),
        rate_desc,
        if settings.record_cursor { "开" } else { "关" },
        t_dev,
        t_enc.saturating_sub(t_dev),
        t_cap.saturating_sub(t_enc),
        request.path.display()
    ));
    diagnostics::log(
        "recording-start",
        Some(&request.output_dir),
        &format!("target={} out={}x{} fps={} hz={}", target.kind_name(), width, height, fps, monitor_hz),
    );
    clear_pending_markers(&cache_dir, &request.path);
    Ok(Recorder {
        stop,
        paused,
        session,
        sink: Some(sink),
        camera: camera_feed,
        audio,
        writer: Some(writer),
        sender,
        path: request.path,
        cache_dir,
        output_dir: request.output_dir,
        trim_memory: settings.trim_memory,
        auto_clean_cache: settings.auto_clean_cache,
        width,
        height,
        requested_fps: fps,
        monitor_hz,
        target_rect: target.rect,
        target_title: target.title.clone(),
        start_warnings: request.warnings,
        _timer: TimerGuard,
    })
}

fn clear_pending_markers(cache_dir: &Path, path: &Path) {
    // 标记文件只保留最新一次录制；旧的异常标记在启动时已经提示过。
    let _ = fs::write(cache_dir.join("current.recording"), path.to_string_lossy().as_bytes());
}

/// 录固定秒数后收尾，用于本机验收。目标按设置里的模式挑选（“每次询问”在这里退回鼠标所在显示器）。
pub fn record_once(settings: &Settings, seconds: u64) -> Result<RecordingSummary> {
    let plan = resolve_output_dir(settings)?;
    let choice = match settings.target {
        TargetMode::Mouse | TargetMode::Ask => TargetChoice::Monitor(targets::mouse_monitor()?.index),
        TargetMode::Last => match settings.last_target {
            Some(saved) => targets::choice_from_saved(saved),
            None => TargetChoice::Monitor(targets::mouse_monitor()?.index),
        },
    };
    let target = match targets::resolve(&choice) {
        Ok(target) => target,
        Err(err) => {
            log::error(format!("沿用上次目标失败，改用鼠标所在显示器：{err}"));
            targets::resolve(&TargetChoice::Monitor(targets::mouse_monitor()?.index))?
        }
    };
    let path = naming::unique_path(&plan.dir, &recframe_core::time::now());
    let mut warnings = Vec::new();
    if let Some(warning) = plan.warning.clone() {
        warnings.push(warning);
    }
    let recorder = start(StartRequest {
        settings,
        target: &target,
        path,
        output_dir: plan.dir,
        warnings,
        pre_audio_wait: None,
    })?;
    thread::sleep(Duration::from_secs(seconds));
    recorder.stop()
}

fn run_writer(
    receiver: Receiver<Msg>,
    request: EncoderRequest,
    ready: mpsc::SyncSender<Result<()>>,
    output_dir: PathBuf,
    in_flight_video: Arc<AtomicUsize>,
    in_flight_audio: Arc<AtomicUsize>,
) -> Result<InnerSummary> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().map_err(fail("初始化写入线程 COM"))?;
    let result = write_session(receiver, request, ready, output_dir, in_flight_video, in_flight_audio);
    unsafe { CoUninitialize() };
    result
}

fn write_session(
    receiver: Receiver<Msg>,
    request: EncoderRequest,
    ready: mpsc::SyncSender<Result<()>>,
    output_dir: PathBuf,
    in_flight_video: Arc<AtomicUsize>,
    in_flight_audio: Arc<AtomicUsize>,
) -> Result<InnerSummary> {
    let width = request.width;
    let height = request.height;
    let path = request.path.clone();
    let encoder = match Encoder::create(request) {
        Ok(encoder) => {
            let _ = ready.send(Ok(()));
            encoder
        }
        Err(err) => {
            let _ = ready.send(Err(Error::message("创建编码器", err.to_string())));
            return Err(err);
        }
    };
    let has_audio = encoder.has_audio();
    let mut writer = Writer {
        encoder,
        origin: None,
        paused_since: None,
        paused_total: 0,
        last_video: 0,
        video_frames: 0,
        audio: AudioTrack { frames: 0, packets: 0, pending: VecDeque::new() },
        abort: None,
        warnings: Vec::new(),
        last_disk_check: Instant::now(),
        output_dir,
    };

    let mut stopping = false;
    while !stopping && writer.abort.is_none() {
        match receiver.recv_timeout(IDLE_FLUSH) {
            Ok(message) => {
                if matches!(message, Msg::Stop) {
                    stopping = true;
                }
                match &message {
                    Msg::Video(_, _, _, _) => {
                        in_flight_video.fetch_sub(1, Ordering::Relaxed);
                    }
                    Msg::Audio(_) => {
                        in_flight_audio.fetch_sub(1, Ordering::Relaxed);
                    }
                    _ => {}
                }
                writer.handle(message);
                // 画面连续到来时 recv_timeout 不会超时，这里也顺便看一眼磁盘。
                writer.check_disk();
            }
            Err(RecvTimeoutError::Timeout) => {
                if writer.paused_since.is_none() {
                    if let Some(origin) = writer.origin {
                        let limit = qpc_to_100ns(qpc_now()) - origin - writer.paused_total - AUDIO_GUARD;
                        if has_audio {
                            writer.advance_audio(limit);
                        }
                    }
                    writer.check_disk();
                }
            }
            Err(RecvTimeoutError::Disconnected) => stopping = true,
        }
    }

    if has_audio && writer.origin.is_some() {
        writer.advance_audio(writer.last_video);
    }
    let video_frames = writer.video_frames;
    let audio_packets = writer.audio.packets;
    let audio_missing = !has_audio || audio_packets == 0;
    let seconds = writer.last_video as f64 / 10_000_000.0;
    let abort = writer.abort.take();
    let mut warnings = std::mem::take(&mut writer.warnings);
    if let Some(reason) = abort {
        if !reason.is_empty() {
            warnings.push(reason);
        }
    }
    let finish_result = writer.encoder.finish();
    if let Err(err) = finish_result {
        if video_frames == 0 {
            let _ = fs::remove_file(&path);
            return Err(Error::message("收尾 MP4", err.to_string()));
        }
        warnings.push(format!("收尾 MP4 没有完全成功：{err}"));
    }
    if video_frames == 0 {
        let _ = fs::remove_file(&path);
        return Err(Error::message("录制", "没有采到任何画面"));
    }
    Ok(InnerSummary {
        path,
        width,
        height,
        frame_written: video_frames,
        seconds,
        audio_packets,
        audio_missing,
        warnings,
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
    /// 第一帧画面的原始时间，音视频都以它为 0 点。
    origin: Option<i64>,
    /// 暂停开始时的原始时间。
    paused_since: Option<i64>,
    /// 已经过去的暂停总时长。
    paused_total: i64,
    /// 最后一帧画面的媒体时间（不含暂停）。
    last_video: i64,
    video_frames: u64,
    audio: AudioTrack,
    /// 非空表示提前收尾，值是给用户看的说明。
    abort: Option<String>,
    warnings: Vec<String>,
    last_disk_check: Instant,
    output_dir: PathBuf,
}

impl Writer {
    fn handle(&mut self, message: Msg) {
        match message {
            Msg::Video(slot, origin_100ns, relative, duration) => {
                if self.paused_since.is_some() || self.abort.is_some() {
                    return;
                }
                let _ = self.origin.get_or_insert(origin_100ns);
                if self.video_frames > 0 && relative <= self.last_video {
                    return;
                }
                if self.encoder.has_audio() {
                    self.advance_audio(relative - AUDIO_GUARD);
                }
                let sample = match slot.0.make_sample() {
                    Ok(sample) => sample,
                    Err(err) => {
                        log::error(format!("构造画面样本失败：{err}"));
                        self.warnings.push(format!("构造画面样本失败（{err}），已停止录制"));
                        self.abort = Some(String::new());
                        return;
                    }
                };
                if let Err(err) = self.encoder.write_video(&sample, relative, duration) {
                    let disk_full = is_disk_full(err.hresult);
                    log::error(format!(
                        "写入第 {} 帧失败（本帧 {}，上一帧 {}）：{err}",
                        self.video_frames + 1,
                        relative,
                        self.last_video
                    ));
                    self.warnings.push(if disk_full {
                        "磁盘空间不足，已停止录制并保留可播放部分".to_string()
                    } else {
                        format!("写入画面帧失败（{err}），已停止录制并尽量保留了文件")
                    });
                    self.abort = Some(String::new());
                    return;
                }
                self.last_video = relative;
                self.video_frames += 1;
            }
            Msg::Audio(packet) => {
                if self.encoder.has_audio() && self.paused_since.is_none() && self.abort.is_none() {
                    self.audio.pending.push_back(packet);
                }
            }
            Msg::Pause => {
                if self.paused_since.is_some() {
                    return;
                }
                let now = qpc_to_100ns(qpc_now());
                if self.encoder.has_audio() && self.origin.is_some() {
                    let limit = now - self.origin.unwrap_or(now) - self.paused_total - AUDIO_GUARD;
                    self.advance_audio(limit);
                }
                self.paused_since = Some(now);
            }
            Msg::Resume => {
                if let Some(started) = self.paused_since.take() {
                    let now = qpc_to_100ns(qpc_now());
                    self.paused_total += (now - started).max(0);
                }
            }
            Msg::Stop => {}
        }
    }

    /// 把 `limit` 之前的音频写进音轨，中间没有包的地方补静音。
    fn advance_audio(&mut self, limit: i64) {
        if limit <= 0 || self.abort.is_some() {
            return;
        }
        let Some(origin) = self.origin else {
            return;
        };
        while let Some(start) = self.audio.pending.front().map(|packet| packet.time_100ns - origin - self.paused_total) {
            if start >= limit {
                break;
            }
            let Some(packet) = self.audio.pending.pop_front() else {
                break;
            };
            let cursor = self.audio.cursor();
            let chunk = if start < cursor {
                // 这段已经补过静音，丢掉重叠的部分。
                let overlap = cursor - start;
                let skip = ((overlap * AUDIO_RATE as i64 + 9_999_999) / 10_000_000) as usize;
                if skip * AUDIO_CHANNELS as usize >= packet.pcm.len() {
                    continue;
                }
                &packet.pcm[skip * AUDIO_CHANNELS as usize..]
            } else {
                if start - cursor >= MIN_SILENCE {
                    if let Err(err) = self.write_silence(start - cursor) {
                        log::error(format!("补静音失败：{err}"));
                    }
                }
                &packet.pcm[..]
            };
            if let Err(err) = self.write_pcm(chunk) {
                self.warnings.push(format!("写入音频包失败（{err}），后面的声音可能缺失"));
                // 音频出问题不直接终止画面录制，把待写队列清掉继续录。
                self.audio.pending.clear();
                return;
            }
            self.audio.packets += 1;
        }
        let gap = limit - self.audio.cursor();
        if gap >= MIN_SILENCE {
            if let Err(err) = self.write_silence(gap) {
                log::error(format!("补静音失败：{err}"));
            }
        }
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
        #[cfg(target_endian = "little")]
        {
            let bytes = unsafe { std::slice::from_raw_parts(pcm.as_ptr() as *const u8, pcm.len() * 2) };
            self.encoder.write_audio(bytes, start, duration)?;
        }
        #[cfg(not(target_endian = "little"))]
        {
            let mut bytes = Vec::with_capacity(pcm.len() * 2);
            for sample in pcm {
                bytes.extend_from_slice(&sample.to_le_bytes());
            }
            self.encoder.write_audio(&bytes, start, duration)?;
        }
        self.audio.frames += frames as u64;
        Ok(())
    }

    /// 录制中周期检查磁盘剩余空间，不够时提前收尾并保留可播放部分。
    fn check_disk(&mut self) {
        if self.last_disk_check.elapsed() < DISK_CHECK_INTERVAL {
            return;
        }
        self.last_disk_check = Instant::now();
        let min_free = min_free_bytes();
        if let Some(free) = diagnostics::free_disk_bytes(&self.output_dir) {
            if free < min_free {
                log::error(format!(
                    "磁盘剩余空间不足（{:.0} MB），提前结束录制",
                    free as f64 / (1024.0 * 1024.0)
                ));
                self.warnings.push(format!(
                    "磁盘剩余空间不足（不到 {} MB），已提前结束录制并保留可播放部分",
                    min_free / (1024 * 1024)
                ));
                self.abort = Some(String::new());
            }
        }
    }
}

fn min_free_bytes() -> u64 {
    std::env::var("RECFRAME_MIN_FREE_BYTES").ok().and_then(|value| value.parse().ok()).unwrap_or(MIN_FREE_BYTES)
}

fn is_disk_full(hresult: i32) -> bool {
    // E_OUTOFMEMORY / ERROR_DISK_FULL (0x70) / HANDLE_DISK_FULL (0x27) / ERROR_WRITE_PROTECT
    let code = (hresult as u32) & 0xFFFF;
    matches!(hresult as u32, 0x8007_0070 | 0x8007_0027 | 0x8007_0013) || matches!(code, 0x70 | 0x27)
}

impl ResolvedTarget {
    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            crate::targets::TargetKind::Monitor => "monitor",
            crate::targets::TargetKind::Window => "window",
            crate::targets::TargetKind::Region => "region",
        }
    }
}
