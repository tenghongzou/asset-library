//! 作業系統相關的小工具。非 Windows 平台都有可用的預設行為。

use std::fs::Metadata;
use std::path::Path;
use std::process::Command;

#[cfg(windows)]
pub fn is_cloud_only(m: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const RECALL_ON_OPEN: u32 = 0x0004_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
    m.file_attributes() & (RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

#[cfg(not(windows))]
pub fn is_cloud_only(_: &Metadata) -> bool {
    false
}

/// 把目前執行緒降為背景優先權：Windows 會一併降低磁碟 I/O 優先權。
#[cfg(windows)]
pub fn background_thread() {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
    };
    // SAFETY: 只作用在目前執行緒的虛擬控制代碼
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
}

#[cfg(not(windows))]
pub fn background_thread() {}

/// 子程序不開主控台視窗，並以低優先權執行。
pub fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const IDLE_PRIORITY_CLASS: u32 = 0x0000_0040;
        cmd.creation_flags(CREATE_NO_WINDOW | IDLE_PRIORITY_CLASS);
    }
    cmd
}

/// 是否為傳統硬碟。無法判斷時回傳 None。
#[cfg(windows)]
pub fn has_seek_penalty(path: &Path) -> Option<bool> {
    use std::os::windows::io::AsRawHandle;
    use std::path::{Component, Prefix};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::IO::DeviceIoControl;
    use windows::Win32::System::Ioctl::{
        DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery,
        STORAGE_PROPERTY_QUERY, StorageDeviceSeekPenaltyProperty,
    };

    let letter = match path.components().next()? {
        Component::Prefix(p) => match p.kind() {
            Prefix::Disk(d) | Prefix::VerbatimDisk(d) => d as char,
            _ => return None,
        },
        _ => return None,
    };
    // 不要求讀寫權限（access_mode 0）就能查詢屬性，不需要系統管理員
    use std::os::windows::fs::OpenOptionsExt;
    let vol = std::fs::OpenOptions::new()
        .access_mode(0)
        .share_mode(3)
        .open(format!(r"\\.\{letter}:"))
        .ok()?;
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceSeekPenaltyProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    let mut out = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
    let mut returned = 0u32;
    // SAFETY: 輸入輸出緩衝區都是本函式的區域變數，長度與型別相符
    unsafe {
        DeviceIoControl(
            HANDLE(vol.as_raw_handle()),
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some(&query as *const _ as *const _),
            size_of_val(&query) as u32,
            Some(&mut out as *mut _ as *mut _),
            size_of_val(&out) as u32,
            Some(&mut returned),
            None,
        )
    }
    .ok()?;
    Some(out.IncursSeekPenalty != 0)
}

#[cfg(not(windows))]
pub fn has_seek_penalty(_: &Path) -> Option<bool> {
    None
}

/// 可瀏覽的最上層位置。
pub fn drives() -> Vec<String> {
    #[cfg(windows)]
    {
        (b'A'..=b'Z')
            .map(|d| format!("{}:\\", d as char))
            .filter(|p| Path::new(p).exists())
            .collect()
    }
    #[cfg(not(windows))]
    {
        vec!["/".into()]
    }
}
