/// 录制状态。Starting、Stopping 期间忽略新的开始快捷键；暂停只在 Recording 与 Paused 之间切换。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordingState {
    Idle,
    Countdown,
    Starting,
    Recording,
    Paused,
    Stopping,
}

impl RecordingState {
    /// 是否已经进入或即将进入录制（用于托盘菜单与提示）。
    pub fn is_busy(self) -> bool {
        matches!(self, Self::Starting | Self::Recording | Self::Paused | Self::Stopping)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "空闲",
            Self::Countdown => "倒计时",
            Self::Starting => "正在启动",
            Self::Recording => "正在录制",
            Self::Paused => "已暂停",
            Self::Stopping => "正在保存",
        }
    }
}
