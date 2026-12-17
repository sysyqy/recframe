use std::fmt;

/// 带出错位置的错误。`hresult` 为 0 表示不是系统调用失败。
#[derive(Debug)]
pub struct Error {
    pub context: String,
    pub hresult: i32,
    pub detail: String,
}

impl Error {
    pub fn new(context: impl Into<String>, hresult: i32, detail: impl Into<String>) -> Self {
        Self {
            context: context.into(),
            hresult,
            detail: detail.into(),
        }
    }

    pub fn message(context: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(context, 0, detail)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.hresult == 0 {
            write!(f, "{}：{}", self.context, self.detail)
        } else {
            write!(f, "{}（0x{:08X}）：{}", self.context, self.hresult as u32, self.detail)
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;