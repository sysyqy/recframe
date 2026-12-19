//! 内置微声效：纯代码合成 48 kHz 16-bit 立体声 WAV，内存播放不占磁盘与资源文件。

use std::f32::consts::PI;
use std::sync::OnceLock;

use recframe_core::settings::SoundStyle;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_SYNC};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK;

const SAMPLE_RATE: u32 = 48_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Start,
    Pause,
    Resume,
    Stop,
}

static WAV_START: OnceLock<Vec<u8>> = OnceLock::new();
static WAV_PAUSE: OnceLock<Vec<u8>> = OnceLock::new();
static WAV_RESUME: OnceLock<Vec<u8>> = OnceLock::new();
static WAV_STOP: OnceLock<Vec<u8>> = OnceLock::new();
static CHIME_START: OnceLock<Vec<u8>> = OnceLock::new();
static CHIME_PAUSE: OnceLock<Vec<u8>> = OnceLock::new();
static CHIME_RESUME: OnceLock<Vec<u8>> = OnceLock::new();
static CHIME_STOP: OnceLock<Vec<u8>> = OnceLock::new();

/// 双音清脆提示：比默认柔和音更高、更明亮，尾音略长，模仿邮件客户端的新消息提示。
fn wav_chime(cue: Cue) -> &'static [u8] {
    match cue {
        Cue::Start => CHIME_START.get_or_init(|| synthesize_soft_click(783.99, 0.10, 1046.50, 0.16, 0.085, 0.17)),
        Cue::Pause => CHIME_PAUSE.get_or_init(|| synthesize_soft_click(1046.50, 0.09, 783.99, 0.14, 0.075, 0.15)),
        Cue::Resume => CHIME_RESUME.get_or_init(|| synthesize_soft_click(783.99, 0.09, 1046.50, 0.14, 0.075, 0.15)),
        Cue::Stop => CHIME_STOP.get_or_init(|| synthesize_soft_click(1046.50, 0.10, 783.99, 0.18, 0.085, 0.16)),
    }
}

fn wav_for(cue: Cue) -> &'static [u8] {
    // 温和短促的器材微声效：低频温润、柔滑包络，避免刺耳高频或电子嗡鸣。
    match cue {
        Cue::Start => WAV_START.get_or_init(|| synthesize_soft_click(440.0, 0.045, 587.33, 0.065, 0.036, 0.14)),
        Cue::Pause => WAV_PAUSE.get_or_init(|| synthesize_soft_click(523.25, 0.040, 392.00, 0.055, 0.034, 0.11)),
        Cue::Resume => WAV_RESUME.get_or_init(|| synthesize_soft_click(392.00, 0.040, 523.25, 0.055, 0.034, 0.11)),
        Cue::Stop => WAV_STOP.get_or_init(|| synthesize_soft_click(587.33, 0.042, 440.00, 0.070, 0.036, 0.12)),
    }
}

/// 同步播放提示音（用于开始录制或恢复录制之前，确保尾音不串进系统音频采集）。
pub fn play_sync(cue: Cue) {
    play_sync_style(cue, SoundStyle::Soft);
}

/// 按所选提示音风格同步播放；系统提示音走 MessageBeep。
pub fn play_sync_style(cue: Cue, style: SoundStyle) {
    match style {
        SoundStyle::System => {
            unsafe {
                let _ = MessageBeep(MB_ICONASTERISK);
            }
            std::thread::sleep(std::time::Duration::from_millis(180));
        }
        other => {
            let bytes = if other == SoundStyle::Chime { wav_chime(cue) } else { wav_for(cue) };
            unsafe {
                let _ = PlaySoundW(
                    PCWSTR(bytes.as_ptr() as *const u16),
                    None,
                    SND_MEMORY | SND_NODEFAULT | SND_SYNC,
                );
            }
        }
    }
}

/// 异步播放提示音（用于暂停冻结之后、录制停止保存之后或设置页试听）。
pub fn play_async(cue: Cue) {
    play_async_style(cue, SoundStyle::Soft);
}

/// 按所选提示音风格异步播放。
pub fn play_async_style(cue: Cue, style: SoundStyle) {
    match style {
        SoundStyle::System => {
            unsafe {
                let _ = MessageBeep(MB_ICONASTERISK);
            }
        }
        other => {
            let bytes = if other == SoundStyle::Chime { wav_chime(cue) } else { wav_for(cue) };
            unsafe {
                let _ = PlaySoundW(
                    PCWSTR(bytes.as_ptr() as *const u16),
                    None,
                    SND_MEMORY | SND_NODEFAULT | SND_ASYNC,
                );
            }
        }
    }
}

fn synthesize_soft_click(f1: f32, d1: f32, f2: f32, d2: f32, second_offset: f32, gain: f32) -> Vec<u8> {
    let total_sec = (second_offset + d2 + 0.018).max(d1 + 0.018);
    let total_frames = (total_sec * SAMPLE_RATE as f32).round() as usize;
    let mut pcm = Vec::with_capacity(total_frames * 2);

    let note = |t: f32, freq: f32, dur: f32| -> f32 {
        if t < 0.0 || t >= dur {
            return 0.0;
        }
        let attack = (t / 0.008).min(1.0);
        let env_in = 0.5 - 0.5 * (PI * attack).cos();
        let decay = (-t * (5.2 / dur.max(0.02))).exp();
        let tail = ((dur - t) / 0.010).clamp(0.0, 1.0);
        // 纯净基频加极轻柔泛音，接近机械快门与光学器材提示音质感。
        let fundamental = (2.0 * PI * freq * t).sin();
        let warmth = 0.06 * (4.0 * PI * freq * t).sin();
        (fundamental + warmth) * env_in * decay * tail
    };

    for i in 0..total_frames {
        let t = i as f32 / SAMPLE_RATE as f32;
        let sample = (note(t, f1, d1) + note(t - second_offset, f2, d2)) * gain;
        let quantized = (sample.clamp(-0.98, 0.98) * i16::MAX as f32).round() as i16;
        pcm.push(quantized);
        pcm.push(quantized);
    }

    encode_wav_stereo(&pcm)
}

fn encode_wav_stereo(samples: &[i16]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36 + data_bytes;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&2u16.to_le_bytes()); // 2 channels
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesized_wav_headers_are_valid() {
        for cue in [Cue::Start, Cue::Pause, Cue::Resume, Cue::Stop] {
            for wav in [wav_for(cue), wav_chime(cue)] {
            assert!(wav.len() > 44);
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            assert_eq!(&wav[36..40], b"data");
            let data_len = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;
            assert_eq!(wav.len(), 44 + data_len);
            }
        }
    }
}
