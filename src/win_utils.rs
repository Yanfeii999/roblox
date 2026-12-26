use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Memory::{SetProcessWorkingSetSizeEx, SETPROCESSWORKINGSETSIZEEX_FLAGS};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS,
    PROCESS_SET_INFORMATION, PROCESS_SET_QUOTA,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OPENFILENAMEW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
    OFN_PATHMUSTEXIST,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, PostMessageW, SW_SHOWNORMAL, WM_KEYDOWN, WM_KEYUP,
};

/// Giữ HANDLE của ROBLOX_singletonMutex và ROBLOX_singletonEvent trong suốt vòng đời ứng dụng
pub struct SingletonMutex {
    mutex_handle: HANDLE,
    event_handle: Option<HANDLE>,
}

impl SingletonMutex {
    pub fn acquire() -> Option<Self> {
        unsafe {
            let mutex_handle = match CreateMutexW(None, true, w!("ROBLOX_singletonMutex")) {
                Ok(h) if !h.is_invalid() => h,
                _ => return None,
            };
            let event_handle = CreateEventW(None, true, false, w!("ROBLOX_singletonEvent"))
                .ok()
                .filter(|h| !h.is_invalid());
            Some(Self {
                mutex_handle,
                event_handle,
            })
        }
    }
}

impl Drop for SingletonMutex {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.mutex_handle);
            if let Some(h) = self.event_handle {
                let _ = CloseHandle(h);
            }
        }
    }
}

/// Mở URI roblox-player: trực tiếp qua Win32 ShellExecuteW
pub fn open_uri(uri: &str) -> Result<(), String> {
    let wide_uri: Vec<u16> = OsStr::new(uri).encode_wide().chain(Some(0)).collect();
    unsafe {
        let res = ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(wide_uri.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        if (res.0 as isize) <= 32 {
            return Err(format!("ShellExecuteW failed with code: {:?}", res.0));
        }
    }
    Ok(())
}

/// Mở hộp thoại Windows để chọn tệp nhạc.
pub fn choose_music_file() -> Option<String> {
    let filter: Vec<u16> = OsStr::new("Tệp nhạc\0*.mp3;*.wav;*.ogg;*.m4a;*.flac\0Tất cả tệp\0*.*\0\0")
        .encode_wide()
        .collect();
    let mut file = vec![0u16; 32_768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: windows::core::PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        lpstrTitle: w!("Chọn tệp nhạc"),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    unsafe {
        if !GetOpenFileNameW(&mut dialog).as_bool() {
            return None;
        }
    }
    let end = file.iter().position(|&ch| ch == 0).unwrap_or(file.len());
    Some(String::from_utf16_lossy(&file[..end]))
}

/// Quét RobloxPlayerBeta.exe, hạ priority xuống BELOW_NORMAL và trim WorkingSet RAM
pub fn optimize_roblox_processes() -> usize {
    let mut optimized_count = 0;
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return 0;
        };

        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };

        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let exe_name = String::from_utf16_lossy(
                    &entry.szExeFile[..entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len())],
                );

                if exe_name.eq_ignore_ascii_case("RobloxPlayerBeta.exe") {
                    if let Ok(proc_handle) = OpenProcess(
                        PROCESS_SET_INFORMATION | PROCESS_SET_QUOTA,
                        false,
                        entry.th32ProcessID,
                    ) {
                        let _ = SetPriorityClass(proc_handle, BELOW_NORMAL_PRIORITY_CLASS);
                        let _ = SetProcessWorkingSetSizeEx(proc_handle, usize::MAX, usize::MAX, SETPROCESSWORKINGSETSIZEEX_FLAGS(0));
                        let _ = CloseHandle(proc_handle);
                        optimized_count += 1;
                    }
                }

                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    optimized_count
}

/// Gửi tín hiệu Anti-AFK (phím F15 ảo) tới tất cả cửa sổ RobloxPlayerBeta.exe đang chạy ngầm
pub fn send_anti_afk_to_roblox() -> usize {
    let mut pids = Vec::new();
    unsafe {
        if let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snapshot, &mut entry).is_ok() {
                loop {
                    let exe_name = String::from_utf16_lossy(
                        &entry.szExeFile[..entry
                            .szExeFile
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(entry.szExeFile.len())],
                    );
                    if exe_name.eq_ignore_ascii_case("RobloxPlayerBeta.exe") {
                        pids.push(entry.th32ProcessID);
                    }
                    if Process32NextW(snapshot, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snapshot);
        }
    }

    if pids.is_empty() {
        return 0;
    }

    struct EnumData {
        pids: Vec<u32>,
        count: usize,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let data = &mut *(lparam.0 as *mut EnumData);
        let mut win_pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
        if data.pids.contains(&win_pid) {
            // Chọn ngẫu nhiên phím tự nhiên (Space, W, A, S, D) để tránh bị phát hiện lặp phím cố định
            let keys: [usize; 5] = [0x20, 0x57, 0x41, 0x53, 0x44];
            let idx = (std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .subsec_nanos() as usize)
                % keys.len();
            let vk = keys[idx];
            let _ = PostMessageW(hwnd, WM_KEYDOWN, WPARAM(vk), LPARAM(0));
            std::thread::sleep(std::time::Duration::from_millis(60));
            let _ = PostMessageW(hwnd, WM_KEYUP, WPARAM(vk), LPARAM(0));
            data.count += 1;
        }
        BOOL(1)
    }

    let mut data = EnumData { pids, count: 0 };
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut data as *mut EnumData as isize));
    }
    data.count
}

#[derive(Clone, Debug, Default)]
pub struct ProcStats {
    pub ram_bytes: u64,
    pub cpu_time_100ns: u64,
    pub disk_bytes: u64,
    pub net_bytes: u64,
}

pub fn roblox_pids() -> Vec<u32> {
    let mut pids = Vec::new();
    unsafe {
        if let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snapshot, &mut entry).is_ok() {
                loop {
                    let exe_name = String::from_utf16_lossy(
                        &entry.szExeFile[..entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len())],
                    );
                    if exe_name.eq_ignore_ascii_case("RobloxPlayerBeta.exe") {
                        pids.push(entry.th32ProcessID);
                    }
                    if Process32NextW(snapshot, &mut entry).is_err() { break; }
                }
            }
            let _ = CloseHandle(snapshot);
        }
    }
    pids
}

pub fn process_stats(pid: u32) -> Option<ProcStats> {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::{GetProcessIoCounters, GetProcessTimes, IO_COUNTERS, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ};
    use windows::Win32::Foundation::FILETIME;
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid).ok()?;
        let mut mem = PROCESS_MEMORY_COUNTERS_EX {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        let ram_bytes = if GetProcessMemoryInfo(handle, &mut mem as *mut _ as *mut PROCESS_MEMORY_COUNTERS, mem.cb).is_ok() {
            mem.PrivateUsage as u64
        } else { 0 };
        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let cpu_time_100ns = if GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user).is_ok() {
            let k = ((kernel.dwHighDateTime as u64) << 32) | kernel.dwLowDateTime as u64;
            let u = ((user.dwHighDateTime as u64) << 32) | user.dwLowDateTime as u64;
            k + u
        } else { 0 };
        let mut io = IO_COUNTERS::default();
        let (disk_bytes, net_bytes) = if GetProcessIoCounters(handle, &mut io).is_ok() {
            (io.ReadTransferCount + io.WriteTransferCount, io.OtherTransferCount)
        } else { (0, 0) };
        let _ = CloseHandle(handle);
        Some(ProcStats { ram_bytes, cpu_time_100ns, disk_bytes, net_bytes })
    }
}

pub fn clean_ram() -> usize {
    let mut count = 0;
    for pid in roblox_pids() {
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_SET_QUOTA, false, pid) {
                let _ = SetProcessWorkingSetSizeEx(handle, usize::MAX, usize::MAX, SETPROCESSWORKINGSETSIZEEX_FLAGS(0));
                let _ = CloseHandle(handle);
                count += 1;
            }
        }
    }
    count
}

pub fn kill_background_tasks() -> usize {
    use windows::Win32::System::Threading::{TerminateProcess, PROCESS_TERMINATE};
    let mut count = 0;
    unsafe {
        if let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snapshot, &mut entry).is_ok() {
                loop {
                    let exe_name = String::from_utf16_lossy(
                        &entry.szExeFile[..entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len())],
                    );
                    if exe_name.eq_ignore_ascii_case("RobloxCrashHandler.exe") {
                        if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, entry.th32ProcessID) {
                            if TerminateProcess(handle, 0).is_ok() { count += 1; }
                            let _ = CloseHandle(handle);
                        }
                    }
                    if Process32NextW(snapshot, &mut entry).is_err() { break; }
                }
            }
            let _ = CloseHandle(snapshot);
        }
    }
    count
}

pub fn boost_game_speed() -> usize {
    use windows::Win32::System::Threading::HIGH_PRIORITY_CLASS;
    let mut count = 0;
    for pid in roblox_pids() {
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_SET_INFORMATION, false, pid) {
                if SetPriorityClass(handle, HIGH_PRIORITY_CLASS).is_ok() { count += 1; }
                let _ = CloseHandle(handle);
            }
        }
    }
    count
}

pub fn system_ram() -> Option<(u64, u64)> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    unsafe {
        let mut st = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if GlobalMemoryStatusEx(&mut st).is_ok() {
            Some((st.ullTotalPhys - st.ullAvailPhys, st.ullTotalPhys))
        } else { None }
    }
}

/// (idle, total) CPU time in 100ns units, straight from kernel32 so no
/// extra `windows` crate feature is needed.
pub fn system_cpu_times() -> Option<(u64, u64)> {
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct FileTime { low: u32, high: u32 }
    extern "system" {
        fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    }
    let to_u64 = |t: FileTime| ((t.high as u64) << 32) | t.low as u64;
    unsafe {
        let (mut idle, mut kernel, mut user) = (FileTime::default(), FileTime::default(), FileTime::default());
        if GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0 {
            return None;
        }
        // Kernel time already includes idle time.
        Some((to_u64(idle), to_u64(kernel) + to_u64(user)))
    }
}

/// Every fixed local drive as (label, used_bytes, total_bytes).
pub fn system_disks() -> Vec<(String, u64, u64)> {
    extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetDiskFreeSpaceExW(root: *const u16, free_avail: *mut u64, total: *mut u64, free: *mut u64) -> i32;
    }
    let mut out = Vec::new();
    unsafe {
        let mask = GetLogicalDrives();
        for i in 0..26u32 {
            if mask & (1u32 << i) == 0 { continue; }
            let letter = (b'A' + i as u8) as char;
            let root: Vec<u16> = format!("{}:\\", letter).encode_utf16().chain(Some(0)).collect();
            if GetDriveTypeW(root.as_ptr()) != 3 { continue; } // DRIVE_FIXED only
            let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
            if GetDiskFreeSpaceExW(root.as_ptr(), &mut avail, &mut total, &mut free) != 0 && total > 0 {
                out.push((format!("{}:", letter), total.saturating_sub(free), total));
            }
        }
    }
    out
}

/// (received_bytes, sent_bytes) totals from `netstat -e`, run hidden.
pub fn network_totals() -> Option<(u64, u64)> {
    use std::os::windows::process::CommandExt;
    let output = std::process::Command::new("netstat")
        .arg("-e")
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let nums: Vec<u64> = line.split_whitespace().filter_map(|t| t.parse::<u64>().ok()).collect();
        if nums.len() == 2 {
            return Some((nums[0], nums[1]));
        }
    }
    None
}

pub fn cpu_name() -> String {
    winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
        .and_then(|k| k.get_value::<String, _>("ProcessorNameString"))
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "N/A".into())
}
