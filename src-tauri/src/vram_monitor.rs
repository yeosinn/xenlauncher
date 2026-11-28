use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_LARGE, PDH_HCOUNTER, PDH_HQUERY,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW,
};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsHungAppWindow, IsWindowVisible, PostMessageW,
    WM_CLOSE,
};
use windows_core::{BOOL, PCWSTR, PWSTR};

const PDH_MORE_DATA: u32 = 0x8000_07D2;

const PROTECTED_PROCS: &[&str] = &[
    "system",
    "idle",
    "smss",
    "csrss",
    "wininit",
    "services",
    "lsass",
    "winlogon",
    "svchost",
    "dwm",
    "fontdrvhost",
    "audiodg",
    "explorer",
    "sihost",
    "taskhostw",
    "ctfmon",
    "conhost",
    "searchhost",
    "shellexperiencehost",
    "startmenuexperiencehost",
    "runtimebroker",
    "securityhealthservice",
    "msmpeng",
    "nvcontainer",
    "nvdisplay.container",
    "xen-launcher",
    "xen",
    "xen-runtime",
    "victory",
];

#[derive(Debug, Clone, Serialize, Default)]
pub struct VramProcessItem {
    pub pid: u32,
    pub exe_name: String,
    pub display_name: String,
    pub vram_mb: u64,
    pub ram_mb: u64,
    pub protected: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct VramSnapshot {
    pub adapter_vram_used_mb: u64,
    pub total_ram_mb: u64,
    pub avail_ram_mb: u64,
    pub free_commit_mb: u64,
    pub top_processes: Vec<VramProcessItem>,
    pub self_vram_mb: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CloseProcessResult {
    pub ok: bool,
    pub message: String,
}

fn to_wide_null(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn collect_pdh_large_array(counter_path: &str) -> Vec<(String, i64)> {
    let mut query = PDH_HQUERY::default();
    let mut counter = PDH_HCOUNTER::default();
    let path_w = to_wide_null(counter_path);
    // SAFETY: standard PDH query lifecycle on local performance counters.
    unsafe {
        if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
            return Vec::new();
        }
        if PdhAddEnglishCounterW(query, PCWSTR(path_w.as_ptr()), 0, &mut counter) != 0 {
            let _ = PdhCloseQuery(query);
            return Vec::new();
        }
        if PdhCollectQueryData(query) != 0 {
            let _ = PdhCloseQuery(query);
            return Vec::new();
        }
        let mut buf_size = 0u32;
        let mut item_count = 0u32;
        let first = PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_LARGE,
            &mut buf_size,
            &mut item_count,
            None,
        );
        if first != PDH_MORE_DATA || buf_size == 0 || item_count == 0 {
            let _ = PdhCloseQuery(query);
            return Vec::new();
        }
        let mut buf = vec![0u8; buf_size as usize];
        let rc = PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_LARGE,
            &mut buf_size,
            &mut item_count,
            Some(buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>()),
        );
        let mut out = Vec::new();
        if rc == 0 {
            let items = std::slice::from_raw_parts(
                buf.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(),
                item_count as usize,
            );
            for it in items {
                if it.szName.0.is_null() {
                    continue;
                }
                let mut len = 0usize;
                while *it.szName.0.add(len) != 0 && len < 512 {
                    len += 1;
                }
                let name = String::from_utf16_lossy(std::slice::from_raw_parts(it.szName.0, len));
                let val = it.FmtValue.Anonymous.largeValue;
                if val > 0 {
                    out.push((name, val));
                }
            }
        }
        let _ = PdhCloseQuery(query);
        out
    }
}

fn parse_pid_from_pdh_instance(instance: &str) -> Option<u32> {
    // Windows formats GPU Process Memory instances as "pid_12345_luid_0x00000000_0x00012345_phys_0"
    let after = instance.strip_prefix("pid_")?;
    let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u32>().ok()
}

fn query_process_name_and_ram(pid: u32) -> (String, String, u64) {
    // SAFETY: OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION) + QueryFullProcessImageNameW + GetProcessMemoryInfo.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (format!("PID {pid}"), format!("Proceso {pid}"), 0);
        };
        let mut path_buf = [0u16; 512];
        let mut size = path_buf.len() as u32;
        let full_path = if QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(path_buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok()
        {
            String::from_utf16_lossy(&path_buf[..size as usize])
        } else {
            String::new()
        };

        let mut mem_c = PROCESS_MEMORY_COUNTERS_EX {
            cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        let ram_mb = if GetProcessMemoryInfo(
            handle,
            (&raw mut mem_c).cast(),
            size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        )
        .is_ok()
        {
            (mem_c.WorkingSetSize as u64) / (1024 * 1024)
        } else {
            0
        };
        let _ = CloseHandle(handle);

        let exe_name = Path::new(&full_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("proceso")
            .to_owned();
        let display_name = friendly_process_name(&exe_name);
        (exe_name, display_name, ram_mb)
    }
}

fn friendly_process_name(exe_stem: &str) -> String {
    match exe_stem.to_ascii_lowercase().as_str() {
        "msedge" | "msedgewebview2" => "Microsoft Edge / WebView".into(),
        "chrome" => "Google Chrome".into(),
        "firefox" => "Mozilla Firefox".into(),
        "opera" => "Opera".into(),
        "brave" => "Brave".into(),
        "discord" => "Discord".into(),
        "steam" | "steamwebhelper" => "Steam".into(),
        "obs64" | "obs32" => "OBS Studio".into(),
        "spotify" => "Spotify".into(),
        "code" => "VS Code".into(),
        "wallpaper32" | "wallpaper64" => "Wallpaper Engine".into(),
        "epicgameslauncher" | "epicwebhelper" => "Epic Games".into(),
        "dwm" => "Escritorio de Windows (dwm)".into(),
        "explorer" => "Explorador de Windows".into(),
        "xen-launcher" => "Xen Launcher".into(),
        "xen-runtime" | "victory" => "Xen Runtime (Juego)".into(),
        _ => exe_stem.to_owned(),
    }
}

pub fn is_protected_process(pid: u32, exe_stem: &str) -> bool {
    let my_pid = unsafe { GetCurrentProcessId() };
    if pid <= 4 || pid == my_pid {
        return true;
    }
    let low = exe_stem.to_ascii_lowercase();
    PROTECTED_PROCS.iter().any(|p| low == *p)
}

pub fn take_vram_snapshot() -> VramSnapshot {
    let mut mem = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let (total_ram_mb, avail_ram_mb, free_commit_mb) =
        if unsafe { GlobalMemoryStatusEx(&mut mem) }.is_ok() {
            (
                mem.ullTotalPhys / (1024 * 1024),
                mem.ullAvailPhys / (1024 * 1024),
                mem.ullAvailPageFile / (1024 * 1024),
            )
        } else {
            (0, 0, 0)
        };

    let adapters = collect_pdh_large_array(r"\GPU Adapter Memory(*)\Dedicated Usage");
    let adapter_vram_used_mb = adapters
        .iter()
        .map(|(_, bytes)| (*bytes as u64) / (1024 * 1024))
        .max()
        .unwrap_or(0);

    let per_inst = collect_pdh_large_array(r"\GPU Process Memory(*)\Dedicated Usage");
    let mut by_pid: HashMap<u32, u64> = HashMap::new();
    for (inst, bytes) in per_inst {
        if let Some(pid) = parse_pid_from_pdh_instance(&inst) {
            let entry = by_pid.entry(pid).or_insert(0);
            *entry = (*entry).max(bytes as u64);
        }
    }

    let my_pid = unsafe { GetCurrentProcessId() };
    let self_vram_mb = by_pid.get(&my_pid).copied().unwrap_or(0) / (1024 * 1024);

    // Group sibling helper processes (Chrome/Edge/Steam tabs) under one display name picking the leader PID,
    // except keeping exact PID when user closes an app cleanly.
    let mut grouped: BTreeMap<String, VramProcessItem> = BTreeMap::new();
    for (pid, vram_bytes) in by_pid {
        let vram_mb = vram_bytes / (1024 * 1024);
        if vram_mb < 16 {
            continue;
        }
        let (exe_name, display_name, ram_mb) = query_process_name_and_ram(pid);
        let protected = is_protected_process(pid, &exe_name);
        grouped
            .entry(display_name.clone())
            .and_modify(|item| {
                item.vram_mb += vram_mb;
                item.ram_mb += ram_mb;
                if vram_mb > 0 && !protected {
                    item.pid = item.pid.min(pid);
                }
            })
            .or_insert(VramProcessItem {
                pid,
                exe_name,
                display_name,
                vram_mb,
                ram_mb,
                protected,
            });
    }

    let mut list: Vec<VramProcessItem> = grouped.into_values().collect();
    list.sort_by(|a, b| b.vram_mb.cmp(&a.vram_mb).then(b.ram_mb.cmp(&a.ram_mb)));
    list.truncate(12);

    VramSnapshot {
        adapter_vram_used_mb,
        total_ram_mb,
        avail_ram_mb,
        free_commit_mb,
        top_processes: list,
        self_vram_mb,
    }
}

pub fn close_vram_consumer(pid: u32) -> CloseProcessResult {
    let (exe_name, display_name, _) = query_process_name_and_ram(pid);
    if is_protected_process(pid, &exe_name) {
        return CloseProcessResult {
            ok: false,
            message: format!("{display_name} es un proceso protegido del sistema o de Xen y no puede cerrarse aquí."),
        };
    }

    // Try graceful WM_CLOSE on top-level windows belonging to PID (or sibling processes with same exe stem).
    struct VisitCtx {
        target_pid: u32,
        posted: usize,
    }
    extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &mut *(lparam.0 as *mut VisitCtx);
            let mut win_pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
            if win_pid == ctx.target_pid && IsWindowVisible(hwnd).as_bool() {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, Default::default(), Default::default());
                ctx.posted += 1;
            }
            BOOL(1)
        }
    }
    let mut ctx = VisitCtx {
        target_pid: pid,
        posted: 0,
    };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&raw mut ctx as isize));
    }
    if ctx.posted > 0 {
        std::thread::sleep(std::time::Duration::from_millis(600));
    }

    // Check if PID exited gracefully; otherwise terminate strictly that single non-protected PID.
    unsafe {
        match OpenProcess(PROCESS_TERMINATE, false, pid) {
            Ok(h) => {
                let _ = TerminateProcess(h, 0);
                let _ = CloseHandle(h);
                CloseProcessResult {
                    ok: true,
                    message: format!("{display_name} cerrado (PID {pid})."),
                }
            }
            Err(_) => CloseProcessResult {
                ok: true,
                message: format!("{display_name} se cerró limpiamente."),
            },
        }
    }
}

/// Checks whether a live child PID has a visible top-level window currently flagged hung by Windows.
pub fn is_process_window_hung(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    struct HungCtx {
        target_pid: u32,
        hung: bool,
    }
    extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &mut *(lparam.0 as *mut HungCtx);
            let mut win_pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
            if win_pid == ctx.target_pid && IsWindowVisible(hwnd).as_bool() && IsHungAppWindow(hwnd).as_bool() {
                ctx.hung = true;
                return BOOL(0);
            }
            BOOL(1)
        }
    }
    let mut ctx = HungCtx {
        target_pid: pid,
        hung: false,
    };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&raw mut ctx as isize));
    }
    ctx.hung
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pdh_pid_and_protects_critical_system_processes() {
        assert_eq!(
            parse_pid_from_pdh_instance("pid_14892_luid_0x00000000_0x00010A4C_phys_0"),
            Some(14892)
        );
        assert!(is_protected_process(4, "System"));
        assert!(is_protected_process(9999, "dwm"));
        assert!(is_protected_process(9999, "explorer"));
        assert!(is_protected_process(9999, "xen-launcher"));
        assert!(!is_protected_process(999999, "chrome"));
    }
}
