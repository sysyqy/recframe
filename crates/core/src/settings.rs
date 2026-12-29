use std::fs;
use std::path::{Path, PathBuf};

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

/// 设置界面可以选的键。第一项是默认的 PrtSc。
pub const KEY_CHOICES: &[(u32, &str)] = &[
    (VK_SNAPSHOT, "PrtSc"),
    (0x70, "F1"),
    (0x71, "F2"),
    (0x72, "F3"),
    (0x73, "F4"),
    (0x74, "F5"),
    (0x75, "F6"),
    (0x76, "F7"),
    (0x77, "F8"),
    (0x78, "F9"),
    (0x79, "F10"),
    (0x7A, "F11"),
    (0x7B, "F12"),
    (0x13, "Pause"),
    (0x2D, "Insert"),
    (0x24, "Home"),
    (0x23, "End"),
    (0x21, "PgUp"),
    (0x22, "PgDn"),
    (0x91, "ScrollLock"),
];

pub fn key_name(key: u32) -> String {
    if let Some((_, name)) = KEY_CHOICES.iter().find(|(code, _)| *code == key) {
        return (*name).to_string();
    }
    match key {
        0x08 => "Backspace".to_string(),
        0x09 => "Tab".to_string(),
        0x20 => "Space".to_string(),
        0x21 => "PgUp".to_string(),
        0x22 => "PgDn".to_string(),
        0x23 => "End".to_string(),
        0x24 => "Home".to_string(),
        0x25 => "Left".to_string(),
        0x26 => "Up".to_string(),
        0x27 => "Right".to_string(),
        0x28 => "Down".to_string(),
        0x2E => "Delete".to_string(),
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(key).unwrap_or('?').to_string(),
        0x60..=0x69 => format!("Num{}", key - 0x60),
        0x6A => "Num*".to_string(),
        0x6B => "Num+".to_string(),
        0x6D => "Num-".to_string(),
        0x6E => "Num.".to_string(),
        0x6F => "Num/".to_string(),
        0x70..=0x87 => format!("F{}", key - 0x6F),
        0x90 => "NumLock".to_string(),
        0xBA => ";".to_string(),
        0xBB => "=".to_string(),
        0xBC => ",".to_string(),
        0xBD => "-".to_string(),
        0xBE => ".".to_string(),
        0xBF => "/".to_string(),
        0xC0 => "`".to_string(),
        0xDB => "[".to_string(),
        0xDC => "\\".to_string(),
        0xDD => "]".to_string(),
        0xDE => "'".to_string(),
        _ => format!("键码 0x{key:02X}"),
    }
}

/// 只保留修饰键和 NOREPEAT，避免存进奇怪的高位。
pub fn normalize_combo(mut combo: KeyCombo) -> KeyCombo {
    combo.modifiers &= MOD_ALT | MOD_CONTROL | MOD_SHIFT | MOD_WIN | MOD_NOREPEAT;
    combo.modifiers |= MOD_NOREPEAT;
    combo
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FpsMode {
    Fixed(u32),
    FollowRefresh,
}

pub const FPS_CHOICES: &[u32] = &[30, 60, 120, 240, 360];

impl FpsMode {
    pub fn requested(self, monitor_hz: u32) -> u32 {
        match self {
            Self::Fixed(fps) => fps,
            Self::FollowRefresh => {
                if (30..=360).contains(&monitor_hz) {
                    monitor_hz
                } else {
                    60
                }
            }
        }
    }

    pub fn describe(self) -> String {
        match self {
            Self::Fixed(fps) => format!("{fps} FPS"),
            Self::FollowRefresh => "跟随显示器刷新率".to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResolutionMode {
    Native,
    Height(u32),
    Custom { max_width: u32, max_height: u32 },
}

pub const RESOLUTION_CHOICES: &[u32] = &[720, 1080, 1440, 2160, 4320];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoCodec {
    H264,
    Hevc,
}

impl VideoCodec {
    pub fn describe(self) -> &'static str {
        match self {
            Self::H264 => "H.264（通用）",
            Self::Hevc => "H.265 / HEVC（省体积）",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitrateMode {
    Auto,
    FixedMbps(u32),
}

pub const BITRATE_CHOICES: &[u32] = &[8, 16, 32, 50];

impl BitrateMode {
    pub fn target_bps(self, width: u32, height: u32, fps: u32) -> u32 {
        self.target_bps_for(VideoCodec::H264, width, height, fps)
    }

    /// 按编码器计算目标码率：智能画质下 H.265 使用约 57% 的码率即可达到接近画质。
    pub fn target_bps_for(self, codec: VideoCodec, width: u32, height: u32, fps: u32) -> u32 {
        match self {
            Self::Auto => {
                let pixels_per_second = width as u64 * height as u64 * fps.max(1) as u64;
                let per_mille = match codec {
                    VideoCodec::H264 => 70,
                    VideoCodec::Hevc => 40,
                };
                let bits = pixels_per_second * per_mille / 1000;
                bits.clamp(2_000_000, 120_000_000) as u32
            }
            Self::FixedMbps(mbps) => mbps.clamp(1, 200) * 1_000_000,
        }
    }

    pub fn is_quality_vbr(self) -> bool {
        matches!(self, Self::Auto)
    }

    pub fn describe(self) -> String {
        match self {
            Self::Auto => "智能画质（推荐）".to_string(),
            Self::FixedMbps(mbps) => format!("{mbps} Mbps"),
        }
    }
}

impl ResolutionMode {
    pub fn describe(self) -> String {
        match self {
            Self::Native => "原生分辨率".to_string(),
            Self::Height(height) => format!("{height}p"),
            Self::Custom { max_width, max_height } => format!("自定义（上限 {max_width}×{max_height}）"),
        }
    }
}

/// 按所选分辨率上限计算输出尺寸：保持宽高比、只缩小不放大、宽高取偶数。
pub fn output_size(source_width: u32, source_height: u32, mode: ResolutionMode) -> (u32, u32) {
    let (sw, sh) = (source_width.max(2), source_height.max(2));
    let (max_w, max_h) = match mode {
        ResolutionMode::Native => (sw, sh),
        ResolutionMode::Height(height) => {
            if sh <= height {
                (sw, sh)
            } else {
                let w = ((sw as u64 * height as u64 + sh as u64 / 2) / sh as u64) as u32;
                (w.max(2), height)
            }
        }
        ResolutionMode::Custom { max_width, max_height } => (max_width.max(2), max_height.max(2)),
    };
    if sw <= max_w && sh <= max_h {
        return (even(sw), even(sh));
    }
    let scale_w = max_w as f64 / sw as f64;
    let scale_h = max_h as f64 / sh as f64;
    let scale = scale_w.min(scale_h);
    let w = even(((sw as f64 * scale).round() as u32).max(2));
    let h = even(((sh as f64 * scale).round() as u32).max(2));
    (w.min(even(max_w)).max(2), h.min(even(max_h)).max(2))
}

fn even(value: u32) -> u32 {
    value & !1
}


/// 取景红框粗细（逻辑像素，按 DPI 放大后再画）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderWidth {
    Thin,
    Normal,
    Thick,
}

impl BorderWidth {
    pub fn px(self) -> f32 {
        match self {
            Self::Thin => 2.0,
            Self::Normal => 3.5,
            Self::Thick => 6.0,
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Self::Thin => "细",
            Self::Normal => "标准",
            Self::Thick => "粗",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Thin => "thin",
            Self::Normal => "normal",
            Self::Thick => "thick",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value {
            "thin" | "1" => Some(Self::Thin),
            "normal" | "2" => Some(Self::Normal),
            "thick" | "3" => Some(Self::Thick),
            _ => None,
        }
    }
}

/// 录制提示音风格。Soft 是内置柔和机械声，Chime 是双音清脆提示，Glass 是玻璃脆响，
/// Marimba 是轻木琴，Tick 是极简点按，Pop 是气泡声，System 走系统提示音。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundStyle {
    Soft,
    Chime,
    Glass,
    Marimba,
    Tick,
    Pop,
    System,
}

impl SoundStyle {
    /// 全部合成风格（不含 System），网页试听列表与合成参数测试按这个顺序使用。
    pub const SYNTH: [SoundStyle; 6] = [
        Self::Soft,
        Self::Chime,
        Self::Glass,
        Self::Marimba,
        Self::Tick,
        Self::Pop,
    ];

    pub fn describe(self) -> &'static str {
        match self {
            Self::Soft => "柔和（默认）",
            Self::Chime => "双音",
            Self::Glass => "玻璃",
            Self::Marimba => "木琴",
            Self::Tick => "极简",
            Self::Pop => "气泡",
            Self::System => "系统提示音",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Soft => "soft",
            Self::Chime => "chime",
            Self::Glass => "glass",
            Self::Marimba => "marimba",
            Self::Tick => "tick",
            Self::Pop => "pop",
            Self::System => "system",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value {
            "soft" => Some(Self::Soft),
            "chime" => Some(Self::Chime),
            "glass" => Some(Self::Glass),
            "marimba" => Some(Self::Marimba),
            "tick" => Some(Self::Tick),
            "pop" => Some(Self::Pop),
            "system" => Some(Self::System),
            _ => None,
        }
    }

    /// 全部可选风格（含 System），设置页下拉按这个顺序列出。
    pub fn all() -> [SoundStyle; 7] {
        [
            Self::Soft,
            Self::Chime,
            Self::Glass,
            Self::Marimba,
            Self::Tick,
            Self::Pop,
            Self::System,
        ]
    }
}

/// 摄像头画中画在录制区域里的角落，默认左上。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl CameraCorner {
    pub fn describe(self) -> &'static str {
        match self {
            Self::TopLeft => "左上",
            Self::TopRight => "右上",
            Self::BottomLeft => "左下",
            Self::BottomRight => "右下",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomRight => "bottom-right",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value {
            "top-left" => Some(Self::TopLeft),
            "top-right" => Some(Self::TopRight),
            "bottom-left" => Some(Self::BottomLeft),
            "bottom-right" => Some(Self::BottomRight),
            _ => None,
        }
    }
}

/// 停止键防误触阈值：0 表示按一下开、按一下关；非 0 表示要按住这么多毫秒才会停止录制。
pub const HOLD_STOP_NONE: u32 = 0;
/// 下拉里保留的四档停止键长按阈值（毫秒）。
pub const HOLD_STOP_CHOICES: &[u32] = &[0, 500, 1000, 1500];

/// 旧配置里的非预设长按值就近归到允许档位；并列时取较短阈值。
pub fn nearest_hold_stop_ms(ms: u32) -> u32 {
    HOLD_STOP_CHOICES
        .iter()
        .copied()
        .min_by_key(|&choice| (ms.abs_diff(choice), choice))
        .unwrap_or(0)
}

/// 把长按阈值换成面向用户的短文案：0 -> “按一下”，800 -> “0.8 秒”，1000 -> “1.0 秒”。
pub fn hold_stop_label(ms: u32) -> String {
    if ms == 0 {
        return "按一下".to_string();
    }
    let rounded_tenths = (ms + 50) / 100;
    format!("{}.{} 秒", rounded_tenths / 10, rounded_tenths % 10)
}

/// 该毫秒值是否正好是下拉里的预设档位（不在预设里则界面显示“自定义”输入）。
pub fn hold_stop_is_preset(ms: u32) -> bool {
    HOLD_STOP_CHOICES.contains(&ms)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetMode {
    /// 录鼠标所在的显示器。
    Mouse,
    /// 每次开始前弹出目标选择。
    Ask,
    /// 沿用上一次的目标，没有记录时退回鼠标所在显示器。
    Last,
}

impl TargetMode {
    pub fn describe(self) -> &'static str {
        match self {
            Self::Mouse => "全屏（当前显示器）",
            Self::Ask => "选择窗口或区域",
            Self::Last => "沿用上次选择",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedTarget {
    Monitor(usize),
    Region { x: i32, y: i32, width: u32, height: u32 },
}

impl SavedTarget {
    pub fn describe(self) -> String {
        match self {
            Self::Monitor(index) => format!("显示器 {}", index + 1),
            Self::Region { x, y, width, height } => format!("区域 {width}×{height}（{x}, {y}）"),
        }
    }
}

/// RECFrame 全部设置。
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub output_dir: PathBuf,
    pub fps: FpsMode,
    pub resolution: ResolutionMode,
    pub codec: VideoCodec,
    pub bitrate: BitrateMode,
    pub record_cursor: bool,
    pub record_system_audio: bool,
    pub record_microphone: bool,
    /// 麦克风设备 ID，空串表示系统默认录音设备。
    pub mic_device: String,
    pub target: TargetMode,
    pub last_target: Option<SavedTarget>,
    pub countdown_seconds: u32,
    pub start_stop: KeyCombo,
    pub pause_resume: KeyCombo,
    pub show_border: bool,
    /// 将取景边框录入成片；默认关闭，只显示红框但不写进视频。
    pub record_border: bool,
    /// 将时间码录入成片；默认关闭，只在屏幕上显示但不写进视频。
    pub record_control_bar: bool,
    pub sound_effects: bool,
    pub trim_memory: bool,
    pub auto_clean_cache: bool,
    pub autostart: bool,
    /// 录完把成片完整路径写进剪贴板。
    pub copy_path: bool,
    /// 保存后弹 Windows 通知（含完整路径）。
    pub notify_saved: bool,
    /// 停止键长按毫秒数；0 表示单击切换。
    pub hold_stop_ms: u32,
    pub border_width: BorderWidth,
    pub sound_style: SoundStyle,
    pub camera_enabled: bool,
    pub camera_device: String,
    pub camera_corner: CameraCorner,
    /// 画中画大小百分比，50..=200。
    pub camera_scale: u32,
    pub camera_mirror: bool,
    /// 启动时联网检查更新并自动安装普通更新；重大更新无论开关都会提示。
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            output_dir: PathBuf::from(r"C:\Recording"),
            fps: FpsMode::Fixed(60),
            resolution: ResolutionMode::Native,
            codec: VideoCodec::H264,
            bitrate: BitrateMode::Auto,
            record_cursor: true,
            record_system_audio: true,
            record_microphone: false,
            mic_device: String::new(),
            target: TargetMode::Mouse,
            last_target: None,
            countdown_seconds: 0,
            start_stop: KeyCombo::new(MOD_NOREPEAT, VK_SNAPSHOT),
            pause_resume: KeyCombo::new(MOD_SHIFT | MOD_NOREPEAT, VK_SNAPSHOT),
            show_border: true,
            record_border: false,
            record_control_bar: false,
            sound_effects: true,
            trim_memory: true,
            auto_clean_cache: true,
            autostart: true,
            copy_path: true,
            notify_saved: false,
            hold_stop_ms: HOLD_STOP_NONE,
            border_width: BorderWidth::Normal,
            sound_style: SoundStyle::Soft,
            camera_enabled: false,
            camera_device: String::new(),
            camera_corner: CameraCorner::TopLeft,
            camera_scale: 100,
            camera_mirror: true,
            auto_update: true,
        }
    }
}

/// 解析 RECFrame 数据根目录：测试隔离优先，生产环境固定为 `%LOCALAPPDATA%\RECFrame`。
pub fn app_data_dir() -> PathBuf {
    resolve_app_data_dir(std::env::var_os("RECFRAME_SETTINGS_DIR"), std::env::var_os("LOCALAPPDATA"))
}

fn resolve_app_data_dir(settings_dir: Option<std::ffi::OsString>, local: Option<std::ffi::OsString>) -> PathBuf {
    match settings_dir {
        Some(dir) => PathBuf::from(dir),
        None => local
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("RECFrame"),
    }
}

impl Settings {
    /// 录制时的缓存目录：输出目录下的 Cache。
    pub fn cache_dir(&self) -> PathBuf {
        self.output_dir.join("Cache")
    }

    /// 数据目录：测试隔离时用 `RECFRAME_SETTINGS_DIR`，默认 `%LOCALAPPDATA%\RECFrame`。
    pub fn settings_dir() -> PathBuf {
        app_data_dir()
    }

    /// 输出目录不可写时的恢复路径。
    pub fn fallback_output_dir() -> PathBuf {
        Self::settings_dir().join("Recording")
    }

    /// 设置文件：默认 `%LOCALAPPDATA%\RECFrame\settings.ini`；测试可用环境变量改到临时目录。
    pub fn default_path() -> PathBuf {
        Self::settings_dir().join("settings.ini")
    }

    /// 修正越界或互相冲突的取值。设置界面和读取文件都会过一遍。
    pub fn normalize(&mut self) {
        self.fps = match self.fps {
            FpsMode::Fixed(fps) if FPS_CHOICES.contains(&fps) => FpsMode::Fixed(fps),
            FpsMode::FollowRefresh => FpsMode::FollowRefresh,
            FpsMode::Fixed(_) => FpsMode::Fixed(60),
        };
        self.resolution = match self.resolution {
            ResolutionMode::Height(h) if RESOLUTION_CHOICES.contains(&h) => ResolutionMode::Height(h),
            ResolutionMode::Height(_) => ResolutionMode::Native,
            ResolutionMode::Custom { max_width, max_height } => ResolutionMode::Custom {
                max_width: max_width.clamp(320, 16384),
                max_height: max_height.clamp(240, 16384),
            },
            ResolutionMode::Native => ResolutionMode::Native,
        };
        self.bitrate = match self.bitrate {
            BitrateMode::Auto => BitrateMode::Auto,
            BitrateMode::FixedMbps(mbps) => BitrateMode::FixedMbps(mbps.clamp(1, 200)),
        };
        self.countdown_seconds = self.countdown_seconds.min(60);
        self.start_stop = normalize_combo(self.start_stop);
        self.pause_resume = normalize_combo(self.pause_resume);
        if self.start_stop.key == 0 {
            self.start_stop = Settings::default().start_stop;
        }
        if self.pause_resume.key == 0 {
            self.pause_resume = Settings::default().pause_resume;
        }
        if self.start_stop == self.pause_resume {
            self.pause_resume = Settings::default().pause_resume;
            if self.start_stop == self.pause_resume {
                self.start_stop = Settings::default().start_stop;
            }
        }
        if self.output_dir.as_os_str().is_empty() {
            self.output_dir = Settings::default().output_dir;
        }
        if self.output_dir.to_string_lossy().contains(['\r', '\n']) {
            self.output_dir = Settings::default().output_dir;
        }
        if self.mic_device.contains(['\r', '\n']) {
            self.mic_device.clear();
        }
        if self.camera_device.contains(['\r', '\n']) {
            self.camera_device.clear();
        }
        self.hold_stop_ms = nearest_hold_stop_ms(self.hold_stop_ms);
        self.camera_scale = ((self.camera_scale.clamp(50, 200) + 2) / 5 * 5).min(200);
    }

    pub fn load() -> Self {
        Self::load_from(&Self::default_path())
    }

    pub fn load_from(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&Self::default_path())
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut copy = self.clone();
        copy.normalize();
        let text = copy.serialize();
        let tmp = path.with_extension("ini.tmp");
        fs::write(&tmp, text.as_bytes())?;
        fs::rename(&tmp, path)
    }

    pub fn serialize(&self) -> String {
        let mut out = String::new();
        out.push_str("# RECFrame settings\n");
        out.push_str(&format!("output_dir={}\n", self.output_dir.display()));
        out.push_str(&format!(
            "fps={}\n",
            match self.fps {
                FpsMode::Fixed(fps) => fps.to_string(),
                FpsMode::FollowRefresh => "follow".to_string(),
            }
        ));
        out.push_str(&format!(
            "resolution={}\n",
            match self.resolution {
                ResolutionMode::Native => "native".to_string(),
                ResolutionMode::Height(h) => format!("{h}p"),
                ResolutionMode::Custom { max_width, max_height } => format!("custom:{max_width}x{max_height}"),
            }
        ));
        out.push_str(&format!(
            "codec={}\n",
            match self.codec {
                VideoCodec::H264 => "h264",
                VideoCodec::Hevc => "hevc",
            }
        ));
        out.push_str(&format!(
            "bitrate={}\n",
            match self.bitrate {
                BitrateMode::Auto => "auto".to_string(),
                BitrateMode::FixedMbps(mbps) => mbps.to_string(),
            }
        ));
        out.push_str(&format!("record_cursor={}\n", self.record_cursor));
        out.push_str(&format!("system_audio={}\n", self.record_system_audio));
        out.push_str(&format!("microphone={}\n", self.record_microphone));
        out.push_str(&format!("mic_device={}\n", self.mic_device));
        out.push_str(&format!(
            "target={}\n",
            match self.target {
                TargetMode::Mouse => "mouse",
                TargetMode::Ask => "ask",
                TargetMode::Last => "last",
            }
        ));
        let last = match self.last_target {
            None => String::new(),
            Some(SavedTarget::Monitor(index)) => format!("monitor:{index}"),
            Some(SavedTarget::Region { x, y, width, height }) => format!("region:{x},{y},{width},{height}"),
        };
        out.push_str(&format!("last_target={last}\n"));
        out.push_str(&format!("countdown={}\n", self.countdown_seconds));
        out.push_str(&format!(
            "start_stop=0x{:X}:0x{:X}\n",
            self.start_stop.modifiers, self.start_stop.key
        ));
        out.push_str(&format!(
            "pause_resume=0x{:X}:0x{:X}\n",
            self.pause_resume.modifiers, self.pause_resume.key
        ));
        out.push_str(&format!("show_border={}\n", self.show_border));
        out.push_str(&format!("record_border={}\n", self.record_border));
        out.push_str(&format!("record_control_bar={}\n", self.record_control_bar));
        out.push_str(&format!("sound_effects={}\n", self.sound_effects));
        out.push_str(&format!("trim_memory={}\n", self.trim_memory));
        out.push_str(&format!("auto_clean_cache={}\n", self.auto_clean_cache));
        out.push_str(&format!("autostart={}\n", self.autostart));
        out.push_str(&format!("copy_video={}\n", self.copy_path));
        out.push_str(&format!("notify_saved={}\n", self.notify_saved));
        out.push_str(&format!("hold_stop_ms={}\n", self.hold_stop_ms));
        out.push_str(&format!("border_width={}\n", self.border_width.key()));
        out.push_str(&format!("sound_style={}\n", self.sound_style.key()));
        out.push_str(&format!("camera_enabled={}\n", self.camera_enabled));
        out.push_str(&format!("camera_device={}\n", self.camera_device));
        out.push_str(&format!("camera_corner={}\n", self.camera_corner.key()));
        out.push_str(&format!("camera_scale={}\n", self.camera_scale));
        out.push_str(&format!("camera_mirror={}\n", self.camera_mirror));
        out.push_str(&format!("auto_update={}\n", self.auto_update));
        out
    }

    fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "output_dir" if !value.is_empty() => settings.output_dir = PathBuf::from(value),
                "fps" => {
                    settings.fps = match value {
                        "follow" => FpsMode::FollowRefresh,
                        other => match other.parse::<u32>() {
                            Ok(fps) => FpsMode::Fixed(fps),
                            Err(_) => settings.fps,
                        },
                    };
                }
                "resolution" => {
                    settings.resolution = match value {
                        "native" => ResolutionMode::Native,
                        other => {
                            if let Some(rest) = other.strip_prefix("custom:") {
                                let mut parts = rest.split(['x', 'X']);
                                match (
                                    parts.next().and_then(|v| v.parse::<u32>().ok()),
                                    parts.next().and_then(|v| v.parse::<u32>().ok()),
                                ) {
                                    (Some(w), Some(h)) => ResolutionMode::Custom { max_width: w, max_height: h },
                                    _ => settings.resolution,
                                }
                            } else if let Some(h) = other.strip_suffix('p').and_then(|v| v.parse::<u32>().ok()) {
                                ResolutionMode::Height(h)
                            } else {
                                settings.resolution
                            }
                        }
                    };
                }
                "codec" => {
                    settings.codec = match value {
                        "hevc" | "h265" | "H265" | "HEVC" => VideoCodec::Hevc,
                        _ => VideoCodec::H264,
                    };
                }
                "bitrate" => {
                    settings.bitrate = match value {
                        "auto" => BitrateMode::Auto,
                        other => match other.parse::<u32>() {
                            Ok(mbps) => BitrateMode::FixedMbps(mbps),
                            Err(_) => settings.bitrate,
                        },
                    };
                }
                "record_cursor" => settings.record_cursor = parse_bool(value, settings.record_cursor),
                "system_audio" => settings.record_system_audio = parse_bool(value, settings.record_system_audio),
                "microphone" => settings.record_microphone = parse_bool(value, settings.record_microphone),
                "mic_device" => settings.mic_device = value.to_string(),
                "target" => {
                    settings.target = match value {
                        "ask" => TargetMode::Ask,
                        "last" => TargetMode::Last,
                        _ => TargetMode::Mouse,
                    };
                }
                "last_target" => {
                    settings.last_target = if let Some(rest) = value.strip_prefix("monitor:") {
                        rest.parse::<usize>().ok().map(SavedTarget::Monitor)
                    } else if let Some(rest) = value.strip_prefix("region:") {
                        let nums: Vec<i64> = rest.split(',').filter_map(|v| v.trim().parse::<i64>().ok()).collect();
                        match nums.as_slice() {
                            [x, y, w, h] if *w > 0 && *h > 0 => Some(SavedTarget::Region {
                                x: *x as i32,
                                y: *y as i32,
                                width: (*w).min(u32::MAX as i64) as u32,
                                height: (*h).min(u32::MAX as i64) as u32,
                            }),
                            _ => None,
                        }
                    } else {
                        None
                    };
                }
                "countdown" => {
                    if let Ok(seconds) = value.parse::<u32>() {
                        settings.countdown_seconds = seconds;
                    }
                }
                "start_stop" => {
                    if let Some(combo) = parse_combo(value) {
                        settings.start_stop = combo;
                    }
                }
                "pause_resume" => {
                    if let Some(combo) = parse_combo(value) {
                        settings.pause_resume = combo;
                    }
                }
                "show_border" => settings.show_border = parse_bool(value, settings.show_border),
                "record_border" => settings.record_border = parse_bool(value, settings.record_border),
                "record_control_bar" => settings.record_control_bar = parse_bool(value, settings.record_control_bar),
                "sound_effects" => settings.sound_effects = parse_bool(value, settings.sound_effects),
                "trim_memory" => settings.trim_memory = parse_bool(value, settings.trim_memory),
                "auto_clean_cache" => settings.auto_clean_cache = parse_bool(value, settings.auto_clean_cache),
                "autostart" => settings.autostart = parse_bool(value, settings.autostart),
                "copy_video" | "copy_path" => settings.copy_path = parse_bool(value, settings.copy_path),
                "notify_saved" => settings.notify_saved = parse_bool(value, settings.notify_saved),
                "hold_stop_ms" => {
                    if let Ok(ms) = value.parse::<u32>() {
                        settings.hold_stop_ms = ms;
                    }
                }
                "border_width" => {
                    if let Some(w) = BorderWidth::from_key(value) {
                        settings.border_width = w;
                    }
                }
                "sound_style" => {
                    if let Some(style) = SoundStyle::from_key(value) {
                        settings.sound_style = style;
                    }
                }
                "camera_enabled" => settings.camera_enabled = parse_bool(value, settings.camera_enabled),
                "camera_device" => settings.camera_device = value.to_string(),
                "camera_corner" => {
                    if let Some(c) = CameraCorner::from_key(value) {
                        settings.camera_corner = c;
                    }
                }
                "camera_scale" => {
                    if let Ok(scale) = value.parse::<u32>() {
                        settings.camera_scale = scale;
                    }
                }
                "camera_mirror" => settings.camera_mirror = parse_bool(value, settings.camera_mirror),
                "auto_update" => settings.auto_update = parse_bool(value, settings.auto_update),
                _ => {}
            }
        }
        settings.normalize();
        settings
    }
}

fn parse_bool(value: &str, fallback: bool) -> bool {
    match value {
        "true" | "1" | "yes" | "on" => true,
        "false" | "0" | "no" | "off" => false,
        _ => fallback,
    }
}

fn parse_combo(value: &str) -> Option<KeyCombo> {
    let (mods, key) = value.split_once(':')?;
    let mods = u32::from_str_radix(mods.trim().trim_start_matches("0x").trim_start_matches("0X"), 16).ok()?;
    let key = u32::from_str_radix(key.trim().trim_start_matches("0x").trim_start_matches("0X"), 16).ok()?;
    Some(normalize_combo(KeyCombo::new(mods, key)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_round_trip() {
        let settings = Settings::default();
        let parsed = Settings::parse(&settings.serialize());
        assert_eq!(settings, parsed);
    }

    #[test]
    fn custom_round_trip() {
        let mut settings = Settings::default();
        settings.output_dir = PathBuf::from(r"D:\clips");
        settings.fps = FpsMode::FollowRefresh;
        settings.resolution = ResolutionMode::Custom { max_width: 1600, max_height: 900 };
        settings.codec = VideoCodec::Hevc;
        settings.bitrate = BitrateMode::FixedMbps(32);
        settings.record_cursor = false;
        settings.record_microphone = true;
        settings.mic_device = "mic-1".to_string();
        settings.target = TargetMode::Last;
        settings.last_target = Some(SavedTarget::Region { x: -100, y: 20, width: 800, height: 600 });
        settings.countdown_seconds = 3;
        settings.start_stop = KeyCombo::new(MOD_CONTROL | MOD_NOREPEAT, 0x7B);
        settings.pause_resume = KeyCombo::new(MOD_ALT | MOD_NOREPEAT, 0x7A);
        settings.show_border = false;
        settings.record_border = true;
        settings.record_control_bar = true;
        settings.sound_effects = false;
        settings.trim_memory = false;
        settings.auto_clean_cache = false;
        settings.autostart = false;
        settings.copy_path = false;
        settings.notify_saved = false;
        settings.hold_stop_ms = 1000;
        settings.border_width = BorderWidth::Thick;
        settings.sound_style = SoundStyle::Chime;
        settings.camera_enabled = true;
        settings.camera_device = "cam-1".to_string();
        settings.camera_corner = CameraCorner::BottomRight;
        settings.camera_scale = 125;
        settings.camera_mirror = false;
        settings.auto_update = false;
        let parsed = Settings::parse(&settings.serialize());
        assert_eq!(settings, parsed);
    }

    #[test]
    fn bitrate_clamps_and_computes_bps() {
        assert_eq!(BitrateMode::FixedMbps(500).target_bps(1920, 1080, 60), 200_000_000);
        assert_eq!(BitrateMode::FixedMbps(0).target_bps(1920, 1080, 60), 1_000_000);
        assert_eq!(BitrateMode::Auto.target_bps(1920, 1080, 60), 8_709_120);
        assert_eq!(BitrateMode::Auto.target_bps_for(VideoCodec::Hevc, 1920, 1080, 60), 4_976_640);
        assert!(BitrateMode::Auto.target_bps(1920, 1080, 240) > BitrateMode::Auto.target_bps(1920, 1080, 120));
        assert!(BitrateMode::Auto.target_bps(1920, 1080, 120) > BitrateMode::Auto.target_bps(1920, 1080, 60));
    }

    #[test]
    fn output_sizes_keep_aspect_and_even() {
        assert_eq!(output_size(1920, 1080, ResolutionMode::Native), (1920, 1080));
        assert_eq!(output_size(1921, 1081, ResolutionMode::Native), (1920, 1080));
        assert_eq!(output_size(1920, 1080, ResolutionMode::Height(720)), (1280, 720));
        assert_eq!(output_size(2560, 1440, ResolutionMode::Height(1080)), (1920, 1080));
        assert_eq!(output_size(1280, 720, ResolutionMode::Height(1080)), (1280, 720));
        assert_eq!(
            output_size(3840, 2160, ResolutionMode::Custom { max_width: 1920, max_height: 1200 }),
            (1920, 1080)
        );
        assert_eq!(
            output_size(1920, 1080, ResolutionMode::Custom { max_width: 800, max_height: 1200 }),
            (800, 450)
        );
        assert_eq!(output_size(1920, 1080, ResolutionMode::Height(2160)), (1920, 1080));
    }

    #[test]
    fn conflicting_hotkeys_fall_back() {
        let mut settings = Settings::default();
        settings.pause_resume = settings.start_stop;
        settings.normalize();
        assert_ne!(settings.start_stop, settings.pause_resume);
        assert_eq!(settings.pause_resume.describe(), "Shift + PrtSc");
    }
}

#[cfg(test)]
mod extra_tests {
    use super::*;

    #[test]
    fn camera_scale_and_hold_stop_are_clamped() {
        let mut s = Settings::default();
        assert_eq!(s.border_width, BorderWidth::Normal);
        assert_eq!(s.camera_corner, CameraCorner::TopLeft);
        assert_eq!(s.hold_stop_ms, 0);
        s.camera_scale = 999;
        s.hold_stop_ms = 50;
        s.normalize();
        assert_eq!(s.camera_scale, 200);
        assert_eq!(s.hold_stop_ms, 0);
        s.camera_scale = 10;
        s.normalize();
        assert_eq!(s.camera_scale, 50);
    }

    #[test]
    fn hold_stop_keeps_four_presets_and_maps_old_values_to_nearest() {
        assert_eq!(HOLD_STOP_CHOICES, &[0, 500, 1000, 1500]);
        let mut s = Settings::default();
        assert_eq!(s.hold_stop_ms, HOLD_STOP_NONE);
        for (input, expected) in [
            (0u32, 0u32),
            (1, 0),
            (300, 500),
            (640, 500),
            (650, 500),
            (860, 1000),
            (1200, 1000),
            (1790, 1500),
            (2000, 1500),
            (5000, 1500),
        ] {
            s.hold_stop_ms = input;
            s.normalize();
            assert_eq!(s.hold_stop_ms, expected, "input {input}");
        }
        assert!(hold_stop_is_preset(1000));
        assert!(!hold_stop_is_preset(800));
        assert_eq!(hold_stop_label(0), "按一下");
        assert_eq!(hold_stop_label(500), "0.5 秒");
        assert_eq!(hold_stop_label(1000), "1.0 秒");
        assert_eq!(hold_stop_label(1500), "1.5 秒");
    }

    #[test]
    fn record_toggle_keys_round_trip() {
        let text = "record_border=true\nrecord_control_bar=true\nshow_border=false\n";
        let s = Settings::parse(text);
        assert!(!s.show_border);
        assert!(s.record_border);
        assert!(s.record_control_bar);
        let reparsed = Settings::parse(&s.serialize());
        assert_eq!(s, reparsed);
    }

    #[test]
    fn record_toggles_default_to_off() {
        let s = Settings::default();
        assert!(!s.record_border);
        assert!(!s.record_control_bar);
    }
}

#[cfg(test)]
mod app_data_path_tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn isolated_dir_overrides_and_default_keeps_recframe_subfolder() {
        let isolated = resolve_app_data_dir(Some(OsString::from(r"C:\Temp\isolate")), Some(OsString::from(r"C:\Users\A\AppData\Local")));
        assert_eq!(isolated, PathBuf::from(r"C:\Temp\isolate"));
        let default_dir = resolve_app_data_dir(None, Some(OsString::from(r"C:\Users\A\AppData\Local")));
        assert_eq!(default_dir, PathBuf::from(r"C:\Users\A\AppData\Local").join("RECFrame"));
    }
}