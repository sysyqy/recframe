//! 内置微声效：纯代码合成 48 kHz 16-bit 立体声 WAV，内存播放不占磁盘与资源文件。

use std::f32::consts::PI;
use std::sync::OnceLock;

use recframe_core::settings::SoundStyle;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_SYNC};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::UI::WindowsAndMessaging::{
    MESSAGEBOX_STYLE, MB_ICONASTERISK, MB_ICONEXCLAMATION, MB_ICONQUESTION, MB_OK,
};

const SAMPLE_RATE: u32 = 48_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Start,
    Pause,
    Resume,
    Stop,
}

impl Cue {
    fn index(self) -> usize {
        match self {
            Cue::Start => 0,
            Cue::Pause => 1,
            Cue::Resume => 2,
            Cue::Stop => 3,
        }
    }
}

/// 一个提示音的参数：第一声（频率 Hz、时长 s）、第二声、第二声起音偏移、总增益。
/// 数值与 docs/design-system.md 第 7 节的合成矩阵一致，网页试听也用同一张表。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CueSpec {
    pub f1: f32,
    pub d1: f32,
    pub f2: f32,
    pub d2: f32,
    pub offset: f32,
    pub gain: f32,
}

const SOFT: [CueSpec; 4] = [
    CueSpec { f1: 523.25, d1: 0.16, f2: 659.25, d2: 0.22, offset: 0.07, gain: 0.16 },
    CueSpec { f1: 587.33, d1: 0.12, f2: 440.00, d2: 0.18, offset: 0.06, gain: 0.13 },
    CueSpec { f1: 440.00, d1: 0.12, f2: 587.33, d2: 0.18, offset: 0.06, gain: 0.13 },
    CueSpec { f1: 659.25, d1: 0.16, f2: 523.25, d2: 0.26, offset: 0.075, gain: 0.15 },
];

const CHIME: [CueSpec; 4] = [
    CueSpec { f1: 783.99, d1: 0.26, f2: 1046.50, d2: 0.34, offset: 0.105, gain: 0.17 },
    CueSpec { f1: 1046.50, d1: 0.22, f2: 783.99, d2: 0.30, offset: 0.09, gain: 0.15 },
    CueSpec { f1: 783.99, d1: 0.22, f2: 1046.50, d2: 0.30, offset: 0.09, gain: 0.15 },
    CueSpec { f1: 1046.50, d1: 0.26, f2: 783.99, d2: 0.38, offset: 0.105, gain: 0.16 },
];

const GLASS: [CueSpec; 4] = [
    CueSpec { f1: 1318.51, d1: 0.10, f2: 1975.53, d2: 0.16, offset: 0.045, gain: 0.12 },
    CueSpec { f1: 1661.22, d1: 0.09, f2: 1244.51, d2: 0.14, offset: 0.04, gain: 0.10 },
    CueSpec { f1: 1244.51, d1: 0.09, f2: 1661.22, d2: 0.14, offset: 0.04, gain: 0.10 },
    CueSpec { f1: 1975.53, d1: 0.10, f2: 1318.51, d2: 0.18, offset: 0.05, gain: 0.11 },
];

const MARIMBA: [CueSpec; 4] = [
    CueSpec { f1: 523.25, d1: 0.18, f2: 783.99, d2: 0.22, offset: 0.09, gain: 0.15 },
    CueSpec { f1: 783.99, d1: 0.15, f2: 587.33, d2: 0.18, offset: 0.08, gain: 0.13 },
    CueSpec { f1: 587.33, d1: 0.15, f2: 783.99, d2: 0.18, offset: 0.08, gain: 0.13 },
    CueSpec { f1: 783.99, d1: 0.18, f2: 523.25, d2: 0.24, offset: 0.09, gain: 0.14 },
];

const TICK: [CueSpec; 4] = [
    CueSpec { f1: 1046.50, d1: 0.045, f2: 1567.98, d2: 0.07, offset: 0.03, gain: 0.12 },
    CueSpec { f1: 880.00, d1: 0.04, f2: 660.00, d2: 0.06, offset: 0.03, gain: 0.10 },
    CueSpec { f1: 660.00, d1: 0.04, f2: 880.00, d2: 0.06, offset: 0.03, gain: 0.10 },
    CueSpec { f1: 1567.98, d1: 0.045, f2: 1046.50, d2: 0.09, offset: 0.035, gain: 0.11 },
];

const POP: [CueSpec; 4] = [
    CueSpec { f1: 392.00, d1: 0.10, f2: 587.33, d2: 0.14, offset: 0.05, gain: 0.15 },
    CueSpec { f1: 523.25, d1: 0.09, f2: 392.00, d2: 0.12, offset: 0.045, gain: 0.13 },
    CueSpec { f1: 392.00, d1: 0.09, f2: 523.25, d2: 0.12, offset: 0.045, gain: 0.13 },
    CueSpec { f1: 587.33, d1: 0.10, f2: 392.00, d2: 0.16, offset: 0.05, gain: 0.14 },
];

/// (频率倍数, 音量, 衰减倍率)
type Partial = (f32, f32, f32);

const PARTIALS_SOFT: &[Partial] = &[(1.0, 1.0, 1.0), (2.0, 0.26, 1.7), (3.01, 0.09, 2.6), (4.17, 0.04, 3.6)];
const PARTIALS_GLASS: &[Partial] = &[(1.0, 1.0, 1.0), (2.76, 0.20, 1.9), (5.40, 0.07, 3.1)];
const PARTIALS_MARIMBA: &[Partial] = &[(1.0, 1.0, 1.0), (4.0, 0.16, 2.6), (9.2, 0.05, 4.2)];
const PARTIALS_TICK: &[Partial] = &[(1.0, 1.0, 1.0), (2.0, 0.10, 2.4), (3.0, 0.035, 3.4)];
const PARTIALS_POP: &[Partial] = &[(1.0, 1.0, 1.0), (2.0, 0.30, 1.5), (3.0, 0.10, 2.2)];

fn synth_index(style: SoundStyle) -> Option<usize> {
    match style {
        SoundStyle::Soft => Some(0),
        SoundStyle::Chime => Some(1),
        SoundStyle::Glass => Some(2),
        SoundStyle::Marimba => Some(3),
        SoundStyle::Tick => Some(4),
        SoundStyle::Pop => Some(5),
        SoundStyle::System => None,
    }
}

fn specs_for(style: SoundStyle) -> &'static [CueSpec; 4] {
    match style {
        SoundStyle::Chime => &CHIME,
        SoundStyle::Glass => &GLASS,
        SoundStyle::Marimba => &MARIMBA,
        SoundStyle::Tick => &TICK,
        SoundStyle::Pop => &POP,
        _ => &SOFT,
    }
}

fn partials_for(style: SoundStyle) -> &'static [Partial] {
    match style {
        SoundStyle::Glass => PARTIALS_GLASS,
        SoundStyle::Marimba => PARTIALS_MARIMBA,
        SoundStyle::Tick => PARTIALS_TICK,
        SoundStyle::Pop => PARTIALS_POP,
        _ => PARTIALS_SOFT,
    }
}

const EMPTY_ROW: [OnceLock<Vec<u8>>; 4] = [const { OnceLock::new() }; 4];
/// 6 种合成风格 × 4 个事件，各缓存一份 WAV。
static CACHE: [[OnceLock<Vec<u8>>; 4]; 6] = [EMPTY_ROW; 6];

/// 取指定风格与事件的合成参数；System 风格不走合成，返回 None。
pub fn cue_params(style: SoundStyle, cue: Cue) -> Option<CueSpec> {
    synth_index(style).map(|_| specs_for(style)[cue.index()])
}

fn wav_for(style: SoundStyle, cue: Cue) -> &'static [u8] {
    match synth_index(style) {
        Some(idx) => CACHE[idx][cue.index()]
            .get_or_init(|| synthesize(specs_for(style)[cue.index()], partials_for(style)))
            .as_slice(),
        None => &[],
    }
}

/// 系统提示音按事件选不同的 MessageBeep 类型。
fn beep_style(cue: Cue) -> MESSAGEBOX_STYLE {
    match cue {
        Cue::Start => MB_ICONASTERISK,
        Cue::Pause => MB_ICONQUESTION,
        Cue::Resume => MB_OK,
        Cue::Stop => MB_ICONEXCLAMATION,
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
                let _ = MessageBeep(beep_style(cue));
            }
            std::thread::sleep(std::time::Duration::from_millis(180));
        }
        other => {
            let bytes = wav_for(other, cue);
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
                let _ = MessageBeep(beep_style(cue));
            }
        }
        other => {
            let bytes = wav_for(other, cue);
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

fn synthesize(spec: CueSpec, partials: &[Partial]) -> Vec<u8> {
    // 钟琴质感的双音提示：基频 + 几个非整数泛音，各自衰减速度不同，起音 4 ms、尾音自然收干。
    // 左右声道差 0.35 ms，声音有一点宽度但不发飘。
    let CueSpec { f1, d1, f2, d2, offset: second_offset, gain } = spec;
    let total_sec = (second_offset + d2 + 0.05).max(d1 + 0.05);
    let total_frames = (total_sec * SAMPLE_RATE as f32).round() as usize;
    let mut pcm = Vec::with_capacity(total_frames * 2);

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
        for &(ratio, amp, damp) in partials {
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

    const CUES: [Cue; 4] = [Cue::Start, Cue::Resume, Cue::Pause, Cue::Stop];

    #[test]
    fn synthesized_wav_headers_are_valid() {
        for style in SoundStyle::SYNTH {
            for cue in CUES {
                let wav = wav_for(style, cue);
                assert!(wav.len() > 44, "{style:?} {cue:?} 应该产出 WAV 数据");
                assert_eq!(&wav[0..4], b"RIFF");
                assert_eq!(&wav[8..12], b"WAVE");
                assert_eq!(&wav[36..40], b"data");
                let data_len = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;
                assert_eq!(wav.len(), 44 + data_len);
                assert_eq!(wav.len() % 4, 0);
            }
        }
    }

    #[test]
    fn every_style_and_cue_has_distinct_sound() {
        let mut seen: Vec<u64> = Vec::new();
        for style in SoundStyle::SYNTH {
            for cue in CUES {
                let wav = wav_for(style, cue);
                let mut hash: u64 = 0xcbf29ce484222325;
                for byte in &wav[44..] {
                    hash ^= *byte as u64;
                    hash = hash.wrapping_mul(0x100000001b3);
                }
                assert!(!seen.contains(&hash), "{style:?} {cue:?} 与其他提示音数据相同");
                seen.push(hash);
            }
        }
        assert_eq!(seen.len(), 24);
    }

    #[test]
    fn cue_params_match_design_matrix() {
        assert_eq!(cue_params(SoundStyle::Soft, Cue::Start).unwrap().f1, 523.25);
        assert_eq!(cue_params(SoundStyle::Chime, Cue::Stop).unwrap().f2, 783.99);
        assert_eq!(cue_params(SoundStyle::Glass, Cue::Start).unwrap().f2, 1975.53);
        assert_eq!(cue_params(SoundStyle::Marimba, Cue::Resume).unwrap().gain, 0.13);
        assert_eq!(cue_params(SoundStyle::Tick, Cue::Pause).unwrap().d1, 0.04);
        assert_eq!(cue_params(SoundStyle::Pop, Cue::Stop).unwrap().d2, 0.16);
        assert!(cue_params(SoundStyle::System, Cue::Start).is_none());
    }

    #[test]
    fn sound_style_keys_and_descriptions_round_trip() {
        for style in SoundStyle::SYNTH {
            assert_eq!(SoundStyle::from_key(style.key()), Some(style));
            assert!(!style.describe().is_empty());
        }
        assert_eq!(SoundStyle::from_key("system"), Some(SoundStyle::System));
        assert_eq!(SoundStyle::Soft.key(), "soft");
        assert_eq!(SoundStyle::all().len(), 7);
    }
}