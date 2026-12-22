//! 程序内诊断：记录 RECFrame 自己的 CPU、内存、句柄和写盘量，供验收与排查使用。
//!
//! 数据写到 %LOCALAPPDATA%\RECFrame\logs\diagnostics.log，每行一条，字段固定：
//! `时间 [阶段] cpu总毫秒 cpu区间占比 工作集MB 私有字节MB 句柄 写入MB 读取MB 空闲磁盘MB 备注`

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use recframe_core::error::Result;
use recframe_core::time::now as local_now;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Memory::{GetProcessHeaps, HeapCompact, HEAP_FLAGS};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessHandleCount, GetProcessIoCounters, GetProcessTimes, SetProcessWorkingSetSize,
    IO_COUNTERS,
};
use std::sync::OnceLock;

use crate::win::fail;

static LAST: OnceLock<Mutex<LastSample>> = OnceLock::new();

struct LastSample {
    at: Instant,
    cpu_100ns: u64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    /// 进程累计 CPU 时间（内核 + 用户），单位 100 纳秒。
    pub cpu_100ns: u64,
    pub working_set: usize,
    pub private_bytes: usize,
    pub handles: u32,
    pub read_bytes: u64,
    pub write_bytes: u64,
    pub other_bytes: u64,
}

impl Sample {
    pub fn cpu_ms(&self) -> f64 {
        self.cpu_100ns as f64 / 10_000.0
    }

    pub fn working_set_mb(&self) -> f64 {
        self.working_set as f64 / (1024.0 * 1024.0)
    }

    pub fn private_mb(&self) -> f64 {
        self.private_bytes as f64 / (1024.0 * 1024.0)
    }
}

pub fn log_path() -> PathBuf {
    let base = std::env::var_os("RECFRAME_SETTINGS_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir);
    base.join("logs").join(format!("RECFrame_diag_{}.log", local_now().date_iso()))
}

pub fn sample() -> Sample {
    let mut out = Sample::default();
    unsafe {
        let process = GetCurrentProcess();
        let mut creation = Default::default();
        let mut exit = Default::default();
        let mut kernel = Default::default();
        let mut user = Default::default();
        if GetProcessTimes(process, &mut creation, &mut exit, &mut kernel, &mut user).is_ok() {
            out.cpu_100ns = filetime_ticks(&kernel).saturating_add(filetime_ticks(&user));
        }
        let mut counters = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        if GetProcessMemoryInfo(process, &mut counters, counters.cb).is_ok() {
            out.working_set = counters.WorkingSetSize;
            out.private_bytes = counters.PagefileUsage;
        }
        let mut handles = 0u32;
        if GetProcessHandleCount(process, &mut handles).is_ok() {
            out.handles = handles;
        }
        let mut io = IO_COUNTERS::default();
        if GetProcessIoCounters(process, &mut io).is_ok() {
            out.read_bytes = io.ReadTransferCount;
            out.write_bytes = io.WriteTransferCount;
            out.other_bytes = io.OtherTransferCount;
        }
    }
    out
}

fn filetime_ticks(value: &windows::Win32::Foundation::FILETIME) -> u64 {
    ((value.dwHighDateTime as u64) << 32) | value.dwLowDateTime as u64
}

/// 输出目录所在磁盘的剩余空间（字节）。目录不存在时看它的上级。
pub fn free_disk_bytes(dir: &Path) -> Option<u64> {
    let mut probe = dir;
    while !probe.exists() {
        probe = probe.parent()?;
    }
    let path = wide(probe);
    let mut available = 0u64;
    unsafe {
        GetDiskFreeSpaceExW(
            windows::core::PCWSTR(path.as_ptr()),
            Some(&mut available),
            None,
            None,
        )
    }
    .ok()?;
    Some(available)
}

fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

/// 记一条诊断。`note` 里不要放路径以外的隐私内容；每次调用都会计算与上一条之间的 CPU 占比。
pub fn log(tag: &str, output_dir: Option<&Path>, note: &str) {
    let now = sample();
    let cpu_percent = {
        let mutex = LAST.get_or_init(|| {
            Mutex::new(LastSample {
                at: Instant::now(),
                cpu_100ns: now.cpu_100ns,
            })
        });
        match mutex.lock() {
            Ok(mut last) => {
                let elapsed = last.at.elapsed().as_secs_f64();
                let delta = now.cpu_100ns.saturating_sub(last.cpu_100ns) as f64 / 10_000.0;
                last.at = Instant::now();
                last.cpu_100ns = now.cpu_100ns;
                if elapsed > 0.05 {
                    delta / (elapsed * 1000.0) * 100.0
                } else {
                    0.0
                }
            }
            Err(_) => 0.0,
        }
    };
    let free_mb = output_dir
        .and_then(free_disk_bytes)
        .map(|bytes| format!("{:.0}", bytes as f64 / (1024.0 * 1024.0)))
        .unwrap_or_else(|| "-".to_string());
    let clean_note = note.replace(['\r', '\n'], " ");
    let line = format!(
        "{} [{}] cpu_total={:.0}ms cpu_interval={:.1}% ws={:.2}MB private={:.2}MB handles={} write={:.2}MB read={:.2}MB free_disk={}MB {}\n",
        local_now().log_timestamp(),
        tag,
        now.cpu_ms(),
        cpu_percent,
        now.working_set_mb(),
        now.private_mb(),
        now.handles,
        now.write_bytes as f64 / (1024.0 * 1024.0),
        now.read_bytes as f64 / (1024.0 * 1024.0),
        free_mb,
        clean_note
    );
    let path = log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = file.write_all(line.as_bytes());
        let _ = file.flush();
    }
}

/// 只修剪 RECFrame 自己进程的工作集，把暂时不用的页交还系统。不需要管理员权限。
pub fn trim_own_working_set() -> Result<(f64, f64)> {
    let before = sample().working_set_mb();
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) }
        .map_err(fail("修剪自身工作集"))?;
    let after = sample().working_set_mb();
    Ok((before, after))
}


/// 录制对象全部 drop 后，压缩进程内 Windows 堆空闲块；这是归还 committed heap，不是修剪工作集。
pub fn compact_process_heaps() -> Result<(f64, f64, usize)> {
    let before = sample().private_bytes as f64 / (1024.0 * 1024.0);
    let mut largest_free = 0usize;
    unsafe {
        let count = GetProcessHeaps(&mut []);
        let mut heaps = vec![HANDLE::default(); count as usize];
        let actual = GetProcessHeaps(&mut heaps);
        for heap in &heaps[..actual as usize] {
            largest_free = largest_free.saturating_add(HeapCompact(*heap, HEAP_FLAGS(0)));
        }
    }
    let after = sample().private_bytes as f64 / (1024.0 * 1024.0);
    Ok((before, after, largest_free))
}

/// 程序启动时记下环境信息，方便把资源数字和机器对上。
pub fn log_environment() {
    let exe = std::env::current_exe().unwrap_or_default();
    let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0);
    let tag = if cfg!(debug_assertions) { "debug" } else { "release" };
    log(
        "startup",
        None,
        &format!(
            "version={} build={} cpus={} exe={}",
            env!("CARGO_PKG_VERSION"),
            tag,
            cpus,
            exe.display()
        ),
    );
}

/// 给设置界面用：让外界能记录“打开设置”这类阶段的资源。
pub fn note_event(tag: &str, output_dir: Option<&Path>) {
    log(tag, output_dir, "");
}

