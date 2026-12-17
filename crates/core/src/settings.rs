use std::path::PathBuf;

/// RegisterHotKey 的修饰键，取值与 Win32 的 MOD_* 相同。
pub const MOD_ALT: u32 = 0x0001;
pub const MOD_CONTROL: u32 = 0x0002;
pub const MOD_SHIFT: u32 = 0x0004;
pub const MOD_WIN: u32 = 0x0008;
/// 按住不放时只触发一次。
pub const MOD_NOREPEAT: u32 = 0x4000;

/// PrtSc 的虚拟键码。
pub const VK_SNAPSHOT: u32 = 0x2C;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyCombo {
    pub modifiers: u32,
    pub key: u32,
}

impl KeyCombo {
    pub const fn new(modifiers: u32, key: u32) -> Self {
        Self { modifiers, key }
    }

    /// 给用户看的写法，例如 "PrtSc"、"Shift + PrtSc"。
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if self.modifiers & MOD_CONTROL != 0 {
            parts.push("Ctrl".to_string());
        }
        if self.modifiers & MOD_ALT != 0 {
            parts.push("Alt".to_string());
        }
        if self.modifiers & MOD_SHIFT != 0 {
            parts.push("Shift".to_string());
        }
        if self.modifiers & MOD_WIN != 0 {
            parts.push("Win".to_string());
        }
        parts.push(key_name(self.key));
        parts.join(" + ")
    }
}

fn key_name(key: u32) -> String {
    match key {
        VK_SNAPSHOT => "PrtSc".to_string(),
        0x20 => "Space".to_string(),
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(key).unwrap_or('?').to_string(),
        0x70..=0x7B => format!("F{}", key - 0x6F),
        _ => format!("键码 0x{key:02X}"),
    }
}

/// V0.1 的默认值。设置界面在第二步加入。
#[derive(Clone, Debug)]
pub struct Settings {
    pub output_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub fps: u32,
    pub record_system_audio: bool,
    pub record_microphone: bool,
    pub countdown_seconds: u32,
    pub start_stop: KeyCombo,
    pub pause_resume: KeyCombo,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            output_dir: PathBuf::from(r"C:\Recording"),
            cache_dir: PathBuf::from(r"C:\Recording\Cache"),
            fps: 60,
            record_system_audio: true,
            record_microphone: false,
            countdown_seconds: 0,
            start_stop: KeyCombo::new(MOD_NOREPEAT, VK_SNAPSHOT),
            pause_resume: KeyCombo::new(MOD_SHIFT | MOD_NOREPEAT, VK_SNAPSHOT),
        }
    }
}