//! 更新检查与安装：启动时和每 6 小时读取仓库发布页的 update.json，校验大小与 SHA-256 后替换程序。
//! 清单里只放版本号、下载地址、安装包哈希和强制更新标记，不放程序正文。

use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};

use recframe_core::log;
use windows::core::PCWSTR;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

pub const MANIFEST_URL: &str =
    "https://github.com/sysyqy/recframe/releases/latest/download/update.json";
pub const RELEASES_PAGE: &str = "https://github.com/sysyqy/recframe/releases/latest";

/// 发布清单 update.json 的内容。force 为 true 表示该版本修了严重问题，不更新就不允许录制。
#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub force: bool,
    pub notes: String,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn parse_manifest(text: &str) -> Option<Manifest> {
    let version = json_value(text, "version")?;
    let url = json_value(text, "url")?;
    let sha256 = json_value(text, "sha256")?;
    if version.is_empty() || url.is_empty() || sha256.len() != 64 {
        return None;
    }
    let size = json_value(text, "size").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let force = json_value(text, "force").map(|v| v == "true").unwrap_or(false);
    let notes = json_value(text, "notes").unwrap_or_default();
    Some(Manifest { version, url, sha256: sha256.to_ascii_lowercase(), size, force, notes })
}

fn json_value(text: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let start = text.find(&pat)?;
    let rest = &text[start + pat.len()..];
    let colon = rest.find(':')?;
    let value = rest[colon + 1..].trim_start();
    if let Some(quoted) = value.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = quoted.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'u' => {
                        let hex: String = chars.by_ref().take(4).collect();
                        out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                    }
                    other => out.push(other),
                },
                c => out.push(c),
            }
        }
        None
    } else {
        let end = value.find([',', '}', '\n']).unwrap_or(value.len());
        Some(value[..end].trim().to_string())
    }
}

pub fn version_tuple(version: &str) -> (u32, u32, u32) {
    let cleaned = version.trim().trim_start_matches(['v', 'V']);
    let mut parts = cleaned.split(|c: char| !c.is_ascii_digit() && c != '.').next().unwrap_or("").split('.');
    let mut next = || parts.next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
    (next(), next(), next())
}

pub fn is_newer(remote: &str, current: &str) -> bool {
    version_tuple(remote) > version_tuple(current)
}

/// 纯 Rust SHA-256，用来校验下载的安装包，不引入额外依赖。
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, value) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(value);
        }
    }
    h.iter().map(|v| format!("{v:08x}")).collect()
}

fn split_url(url: &str) -> Result<(String, String, u16, bool), String> {
    let (secure, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err("更新地址不是 http(s)".to_string());
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rfind(':') {
        Some(i) => (&authority[..i], Some(authority[i + 1..].parse::<u16>().map_err(|_| "更新地址端口无效".to_string())?)),
        None => (authority, None),
    };
    if host.is_empty() {
        return Err("更新地址缺少主机名".to_string());
    }
    let port = port.unwrap_or(if secure { 443 } else { 80 });
    Ok((host.to_string(), path.to_string(), port, secure))
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn http_get(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let (host, path, port, secure) = split_url(url)?;
    let host_w = wide(&host);
    let path_w = wide(&path);
    let agent_w = wide("RECFrame-Updater/1.0");
        let headers_text = "Accept: application/json, application/octet-stream\r\nCache-Control: no-cache\r\n\0";
        let headers: Vec<u16> = headers_text.encode_utf16().collect();
        let headers_slice = &headers[..headers.len() - 1];
        unsafe {
            let session = WinHttpOpen(
                PCWSTR(agent_w.as_ptr()),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            );
            if session.is_null() {
                return Err("无法初始化 WinHTTP".to_string());
            }
            let _ = WinHttpSetTimeouts(session, 5000, 5000, 8000, 15000);
            let connect = WinHttpConnect(session, PCWSTR(host_w.as_ptr()), port, 0);
            if connect.is_null() {
                let _ = WinHttpCloseHandle(session);
                return Err("无法连接更新服务器".to_string());
            }
            let verb_w = wide("GET");
            let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
            let request = WinHttpOpenRequest(
                connect,
                PCWSTR(verb_w.as_ptr()),
                PCWSTR(path_w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                flags,
            );
            let mut result: Result<Vec<u8>, String> = Ok(Vec::new());
            if request.is_null() {
                result = Err("无法创建更新请求".to_string());
            } else {
                if let Err(err) = WinHttpSendRequest(request, Some(headers_slice), None, 0, 0, 0) {
                result = Err(format!("发送更新请求失败：{err}"));
            } else if let Err(err) = WinHttpReceiveResponse(request, std::ptr::null_mut()) {
                result = Err(format!("读取更新响应失败：{err}"));
            } else {
                let mut status = 0u32;
                let mut len = std::mem::size_of::<u32>() as u32;
                let _ = WinHttpQueryHeaders(
                    request,
                    WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                    PCWSTR::null(),
                    Some(&mut status as *mut u32 as *mut c_void),
                    &mut len,
                    std::ptr::null_mut(),
                );
                if status != 200 {
                    result = Err(format!("更新服务器返回 HTTP {status}"));
                } else {
                    let mut data = Vec::new();
                    let mut buffer = vec![0u8; 32768];
                    loop {
                        let mut read = 0u32;
                        match WinHttpReadData(
                            request,
                            buffer.as_mut_ptr() as *mut c_void,
                            buffer.len() as u32,
                            &mut read,
                        ) {
                            Ok(()) => {}
                            Err(err) => {
                                result = Err(format!("下载更新数据失败：{err}"));
                                break;
                            }
                        }
                        if read == 0 {
                            break;
                        }
                        data.extend_from_slice(&buffer[..read as usize]);
                        if data.len() > max_bytes {
                            result = Err("下载内容超过大小上限".to_string());
                            break;
                        }
                    }
                    if result.is_ok() {
                        result = Ok(data);
                    }
                }
            }
            let _ = WinHttpCloseHandle(request);
        }
        let _ = WinHttpCloseHandle(connect);
        let _ = WinHttpCloseHandle(session);
        result
    }
}

/// 联网读取 update.json；只有远端版本比当前新时才返回清单。
fn manifest_url() -> String {
    // 仅用于本地验收：未设置环境变量时生产路径仍读取 GitHub release 的 update.json。
    std::env::var("RECFRAME_UPDATE_URL").unwrap_or_else(|_| MANIFEST_URL.to_string())
}

pub fn check() -> Result<Option<Manifest>, String> {
    let body = http_get(&manifest_url(), 64 * 1024)?;
    let text = String::from_utf8(body).map_err(|_| "更新清单不是 UTF-8 文本".to_string())?;
    let manifest = parse_manifest(&text).ok_or_else(|| "更新清单格式无法识别".to_string())?;
    if !is_newer(&manifest.version, current_version()) {
        return Ok(None);
    }
    Ok(Some(manifest))
}

fn update_dir() -> PathBuf {
    recframe_core::settings::app_data_dir().join("update")
}

/// 下载安装包到本地并校验大小与 SHA-256，不改动正在运行的程序。
pub fn download_staged(manifest: &Manifest) -> Result<PathBuf, String> {
    log::info(format!(
        "开始下载更新 v{}：{}{}",
        manifest.version,
        manifest.url,
        if manifest.size > 0 { format!("（{} 字节）", manifest.size) } else { String::new() }
    ));
    let data = http_get(&manifest.url, 256 * 1024 * 1024)?;
    if manifest.size > 0 && data.len() as u64 != manifest.size {
        return Err(format!("安装包大小不符（应为 {}，实际 {}）", manifest.size, data.len()));
    }
    let digest = sha256_hex(&data);
    if !digest.eq_ignore_ascii_case(&manifest.sha256) {
        return Err(format!("安装包 SHA-256 不匹配（清单 {}，实际 {digest}）", manifest.sha256));
    }
    let dir = update_dir();
    fs::create_dir_all(&dir).map_err(|err| format!("创建更新目录失败：{err}"))?;
    let path = dir.join(format!("RECFrame_update_{}.exe", manifest.version));
    fs::write(&path, &data).map_err(|err| format!("写入更新文件失败：{err}"))?;
    log::info(format!("更新包已校验并保存：{}（SHA-256 {digest}）", path.display()));
    Ok(path)
}

/// 用已校验的新程序替换当前 exe：先改名旧程序，再放入新程序并启动。
pub fn apply_and_restart(staged: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|err| format!("找不到当前程序路径：{err}"))?;
    let mut old_os = exe.as_os_str().to_owned();
    old_os.push(".old");
    let old = PathBuf::from(old_os);
    let _ = fs::remove_file(&old);
    fs::rename(&exe, &old).map_err(|err| format!("无法替换正在运行的程序：{err}"))?;
    if let Err(err) = fs::copy(staged, &exe) {
        let _ = fs::rename(&old, &exe);
        return Err(format!("写入新程序失败：{err}"));
    }
    let _ = fs::remove_file(staged);
    let exe_wide = wide(&exe.to_string_lossy());
    let handle = unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("open"),
            PCWSTR(exe_wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if handle.0 as isize <= 32 {
        return Err("启动新版本失败".to_string());
    }
    log::info(format!("已替换程序并启动新版本：{}", exe.display()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn manifest_parses_escaped_notes() {
        let text = r#"{"version":"0.5.0","url":"https://github.com/sysyqy/recframe/releases/download/v0.5.0/RECFrame_QY.exe","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","size":580821,"force":true,"notes":"修复保存路径问题\n第二行"}"#;
        let m = parse_manifest(text).unwrap();
        assert_eq!(m.version, "0.5.0");
        assert!(m.force);
        assert_eq!(m.size, 580821);
        assert_eq!(m.notes, "修复保存路径问题\n第二行");
    }

    #[test]
    fn version_comparison_is_numeric() {
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(!is_newer("0.5.0", "0.5.0"));
        assert!(is_newer("v1.0.0", "0.5.0"));
    }
}

