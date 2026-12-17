/// 录制状态。Starting 和 Stopping 期间忽略新的快捷键和菜单操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordingState {
    Idle,
    Starting,
    Recording,
    Stopping,
}