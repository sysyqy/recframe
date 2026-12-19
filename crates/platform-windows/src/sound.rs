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
        Cue::Start => CHIME_START.get_or_init(|| synthesize_soft_click(783.99, 0.26, 1046.50, 0.34, 0.105, 0.17)),
        Cue::Pause => CHIME_PAUSE.get_or_init(|| synthesize_soft_click(1046.50, 0.22, 783.99, 0.30, 0.09, 0.15)),
        Cue::Resume => CHIME_RESUME.get_or_init(|| synthesize_soft_click(783.99, 0.22, 1046.50, 0.30, 0.09, 0.15)),
        Cue::Stop => CHIME_STOP.get_or_init(|| synthesize_soft_click(1046.50, 0.26, 783.99, 0.38, 0.105, 0.16)),
    }
}

fn wav_for(cue: Cue) -> &'static [u8] {
    // 温和短促的器材微声效：低频温润、柔滑包络，避免刺耳高频或电子嗡鸣。
    match cue {
        Cue::Start => WAV_START.get_or_init(|| synthesize_soft_click(523.25, 0.16, 659.25, 0.22, 0.07, 0.16)),
        Cue::Pause => WAV_PAUSE.get_or_init(|| synthesize_soft_click(587.33, 0.12, 440.00, 0.18, 0.06, 0.13)),
        Cue::Resume => WAV_RESUME.get_or_init(|| synthesize_soft_click(440.00, 0.12, 587.33, 0.18, 0.06, 0.13)),
        Cue::Stop => WAV_STOP.get_or_init(|| synthesize_soft_click(659.25, 0.16, 523.25, 0.26, 0.075, 0.15)),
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
    // 钟琴质感的双音提示：基频 + 几个非整数泛音，各自衰减速度不同，起音 4 ms、尾音自然收干。
    // 左右声道差 0.35 ms，声音有一点宽度但不发飘，接近高端相机快门与邮件客户端提示音之间的听感。
    let total_sec = (second_offset + d2 + 0.05).max(d1 + 0.05);
    let total_frames = (total_sec * SAMPLE_RATE as f32).round() as usize;
    let mut pcm = Vec::with_capacity(total_frames * 2);

    // (频率倍数, 音量, 衰减倍率)
    const PARTIALS: [(f32, f32, f32); 4] = [(1.0, 1.0, 1.0), (2.0, 0.26, 1.7), (3.01, 0.09, 2.6), (4.17, 0.04, 3.6)];

    let note = |t: f32, freq: f32, dur: f32| -> f32 {
        if t < 0.0 || t >= dur {
            return 0.0;
        }
        let attack = (t / 0.004).min(1.0);
        let env_in = 0.5 - 0.5 * (PI * attack).cos();
        let base_decay = 5.6 / dur.max(0.03);
        let tail = ((dur - t) / 0.045).clamp(0.0, 1.0);
        let tail = tail * tail;
        let mut sum = 0.0;
        for (ratio, amp, damp) in PARTIALS {
            sum += amp * (-t * base_decay * damp).exp() * (2.0 * PI * freq * ratio * t).sin();
        }
        sum * env_in * tail
    };

    let width = 0.00035f32;
    for i in 0..total_frames {
        let t = i as f32 / SAMPLE_RATE as f32;
        let mono = (note(t, f1, d1) + note(t - second_offset, f2, d2)) * gain;
        let side = (note(t - width, f1, d1) + note(t - second_offset - width, f2, d2)) * gain;
        let left = (mono * 0.7 + side * 0.3) * 0.94;
        let right = (side * 0.7 + mono * 0.3) * 0.94;
        pcm.push((left.clamp(-0.98, 0.98) * i16::MAX as f32).round() as i16);
        pcm.push((right.clamp(-0.98, 0.98) * i16::MAX as f32).round() as i16);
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
