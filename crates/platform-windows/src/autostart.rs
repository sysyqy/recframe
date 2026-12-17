//! 开机自启动：当前用户的 Run 注册表项，不需要管理员权限。

use std::path::PathBuf;

use recframe_core::error::{Error, Result};
use recframe_core::log;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
};

use crate::win::wide;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "RecFrame";

fn open_key(access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Result<HKEY> {
    let subkey = wide(RUN_KEY);
    let mut key = HKEY::default();
    let code = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), Some(0), access, &mut key) };
    if code != ERROR_SUCCESS {
        return Err(Error::message("打开开机启动项", format!("注册表错误 {}", code.0)));
    }
    Ok(key)
}

fn close(key: HKEY) {
    let _ = unsafe { RegCloseKey(key) };
}

/// 注册表里是否已经有 RecFrame 的启动项。
pub fn is_enabled() -> bool {
    let Ok(key) = open_key(KEY_QUERY_VALUE) else {
        return false;
    };
    let name = wide(VALUE_NAME);
    let code = unsafe { RegQueryValueExW(key, PCWSTR(name.as_ptr()), None, None, None, None) };
    close(key);
    code == ERROR_SUCCESS
}

/// 把当前程序写进开机启动项。值形如 "C:\path\recframe.exe"。
pub fn enable() -> Result<()> {
    let exe = std::env::current_exe().map_err(|err| Error::message("读取程序路径", err.to_string()))?;
    let command = format!("\"{}\"", exe.display());
    let subkey = wide(RUN_KEY);
    let mut key = HKEY::default();
    let code = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
    };
    if code != ERROR_SUCCESS {
        return Err(Error::message("打开发开机启动项", format!("注册表错误 {}", code.0)));
    }
    let name = wide(VALUE_NAME);
    let bytes = (command.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>())
        .iter()
        .flat_map(|unit| unit.to_le_bytes())
        .collect::<Vec<u8>>();
    let code = unsafe { RegSetValueExW(key, PCWSTR(name.as_ptr()), Some(0), REG_SZ, Some(&bytes)) };
    close(key);
    if code != ERROR_SUCCESS {
        return Err(Error::message("写入开机启动项", format!("注册表错误 {}", code.0)));
    }
    Ok(())
}

/// 删除开机启动项。本来就没有也算成功。
pub fn disable() -> Result<()> {
    let key = match open_key(KEY_SET_VALUE) {
        Ok(key) => key,
        Err(_) => return Ok(()),
    };
    let name = wide(VALUE_NAME);
    let code = unsafe { RegDeleteValueW(key, PCWSTR(name.as_ptr())) };
    close(key);
    if code != ERROR_SUCCESS && code != ERROR_FILE_NOT_FOUND {
        return Err(Error::message("删除开机启动项", format!("注册表错误 {}", code.0)));
    }
    Ok(())
}

/// 让注册表和设置里的开关保持一致。
pub fn reconcile(enabled: bool) -> Result<()> {
    if enabled {
        let exe = std::env::current_exe().map_err(|err| Error::message("读取程序路径", err.to_string()))?;
        let expected = format!("\"{}\"", exe.display());
        let mut already = None;
        if let Ok(key) = open_key(KEY_QUERY_VALUE) {
            let name = wide(VALUE_NAME);
            let mut kind = Default::default();
            let mut size = 0u32;
            if unsafe { RegQueryValueExW(key, PCWSTR(name.as_ptr()), None, Some(&mut kind), None, Some(&mut size)) }
                == ERROR_SUCCESS
                && size > 0
            {
                let mut bytes = vec![0u8; size as usize];
                if unsafe {
                    RegQueryValueExW(key, PCWSTR(name.as_ptr()), None, Some(&mut kind), Some(bytes.as_mut_ptr()), Some(&mut size))
                } == ERROR_SUCCESS
                {
                    let units: Vec<u16> = bytes
                        .chunks_exact(2)
                        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                        .take_while(|unit| *unit != 0)
                        .collect();
                    already = Some(String::from_utf16_lossy(&units));
                }
            }
            close(key);
        }
        if already.as_deref() == Some(expected.as_str()) {
            return Ok(());
        }
        enable()?;
        log::info(format!("已写入开机启动项：{expected}"));
    } else if is_enabled() {
        disable()?;
        log::info("已移除开机启动项");
    }
    Ok(())
}

/// 给设置界面用：当前程序自身的路径。
pub fn current_command() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}
