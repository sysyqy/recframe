#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::process::ExitCode;

use recframe_core::{log, settings::Settings};
use recframe_platform_windows as platform;

const USAGE: &str = "\
RECFrame：按一下 PrtSc 录屏的 Windows 小工具

用法：
  recframe                 常驻托盘，PrtSc 开始或结束录制
  recframe --record <秒>   录固定秒数后退出，用于验收
  recframe --version       显示版本
  recframe --help          显示这段说明

录像保存在 C:\\Recording。";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        platform::attach_parent_console();
    }
    let mut seconds: Option<u64> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--help" | "-h" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "--version" | "-V" => {
                println!("recframe {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--record" => {
                let Some(value) = args.get(index + 1).and_then(|value| value.parse::<u64>().ok()) else {
                    eprintln!("--record 后面要跟秒数");
                    return ExitCode::from(2);
                };
                seconds = Some(value.clamp(1, 3600));
                index += 1;
            }
            other => {
                eprintln!("不认识的参数：{other}");
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
        index += 1;
    }

    recframe_platform_windows::time::init();
    let settings = Settings::load();
    let once = seconds.is_some();
    if let Err(err) = log::init(&log::default_path(), once) {
        eprintln!("日志文件打不开：{err}");
    }
    #[cfg(debug_assertions)]
    {
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            recframe_core::log::error(format!("程序崩溃：{info}"));
            default_hook(info);
        }));
    }
    if let Err(err) = platform::init() {
        eprintln!("启动失败：{err}");
        return ExitCode::FAILURE;
    }
    match seconds {
        Some(seconds) => record_once(settings, seconds),
        None => match platform::run_tray(settings) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                log::error(format!("托盘程序退出：{err}"));
                eprintln!("{err}");
                ExitCode::FAILURE
            }
        },
    }
}

fn record_once(settings: Settings, seconds: u64) -> ExitCode {
    println!("开始录制 {seconds} 秒……");
    match platform::record_once(&settings, seconds) {
        Ok(summary) => {
            println!("已保存：{}", summary.path.display());
            println!(
                "目标：{}；画面：{}×{}，请求 {} FPS，实际约 {:.1} FPS，{} 帧（其中补帧 {}），丢弃 {} 帧，出错 {} 帧",
                summary.target_title,
                summary.width,
                summary.height,
                summary.requested_fps,
                summary.actual_fps,
                summary.video_frames,
                summary.duplicated_frames,
                summary.dropped_frames,
                summary.frame_errors
            );
            if summary.audio_missing {
                println!("声音：没有采到");
            } else {
                println!("声音：{} 包", summary.audio_packets);
            }
            println!("时长：{:.2} 秒；大小：{:.2} MB", summary.seconds, summary.bytes as f64 / (1024.0 * 1024.0));
            if let Some((before, after)) = summary.trimmed {
                println!("工作集：{before:.1} MB → {after:.1} MB");
            }
            for warning in &summary.warnings {
                println!("提示：{warning}");
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            log::error(format!("录制失败：{err}"));
            eprintln!("录制失败：{err}");
            ExitCode::FAILURE
        }
    }
}
