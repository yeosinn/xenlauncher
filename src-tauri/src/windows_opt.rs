use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::Win32::Foundation::{ERROR_SUCCESS, HMODULE};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
    DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3,
    IDXGIFactory1,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, KEY_WRITE, REG_MULTI_SZ,
    REG_SZ, REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW,
};
use windows::Win32::System::SystemInformation::{
    FirmwareTypeUefi, GetFirmwareType, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows_core::{Interface, PCSTR, PCWSTR, w};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Official Microsoft.Direct3D.D3D12 1.620.2 x64 D3D12Core.dll SHA-256.
pub const AGILITY_VERSION: &str = "1.620.2";
pub const AGILITY_SHA256: &str =
    "70a6d47d335b4a15180544c01a35b84474522a369dc582d85fe057313a3aeaa0";

const POWER_HIGH_GUID: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
const POWER_ULTIMATE_GUID: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";
const POWER_OVERLAY_BEST_PERF: &str = "ded574b5-45a0-4f42-8737-46345c09c238";

// NVAPI DRS constants & function IDs (System32 nvapi64.dll only)
const NVDRS_STR_BYTES: usize = 4096; // 2048 UTF-16 code units
const NVDRS_PROFILE_SIZE: usize = 4 + NVDRS_STR_BYTES + 16; // NVDRS_PROFILE_V1
const NVDRS_APP_SIZE: usize = 8 + 4 * NVDRS_STR_BYTES + 4 + NVDRS_STR_BYTES; // NVDRS_APPLICATION_V4
const NVDRS_SETTING_SIZE: usize = 4 + NVDRS_STR_BYTES + 20 + 2 * 4100; // NVDRS_SETTING_V1
const NVDRS_CURRENT_VALUE_OFFSET: usize = 4 + NVDRS_STR_BYTES + 20 + 4100;

const NV_ID_INIT: u32 = 0x0150_E828;
const NV_ID_CREATE_SESSION: u32 = 0x0694_D52E;
const NV_ID_LOAD_SETTINGS: u32 = 0x375D_BD6B;
const NV_ID_FIND_APP: u32 = 0xEEE5_66B2;
const NV_ID_FIND_PROFILE: u32 = 0x7E4A_9A0B;
const NV_ID_CREATE_PROFILE: u32 = 0xCC17_6068;
const NV_ID_CREATE_APP: u32 = 0x4347_A9DE;
const NV_ID_SET_SETTING_EX: u32 = 0x8A2C_F5F5;
const NV_ID_SET_SETTING: u32 = 0x577D_D202;
const NV_ID_GET_SETTING_EX: u32 = 0xEA99_498D;
const NV_ID_GET_SETTING: u32 = 0x73BF_8338;
const NV_ID_SAVE_SETTINGS: u32 = 0xFCBC_7E14;
const NV_ID_DESTROY_SESSION: u32 = 0xDAD9_CFF8;

const DRS_SMOOTH_MOTION_ENABLE: u32 = 0xB0D3_84C0;
const DRS_SMOOTH_MOTION_APIS: u32 = 0xB0CC_0875;
const DRS_REBAR_ENABLE: u32 = 0x000F_00BA;
const DRS_REBAR_ENABLE_V2: u32 = 0x000B_FA21;
const DRS_REBAR_OPTIONS: u32 = 0x000F_00BB;

const PROFILE_NAME: &str = "Xen Runtime";

#[derive(Debug, Clone, Serialize, Default)]
pub struct GpuAdapterDetail {
    pub name: String,
    pub vendor_id: u32,
    pub vendor_name: String,
    pub dedicated_mb: u64,
    pub shared_mb: u64,
    pub budget_mb: u64,
    pub used_mb: u64,
    pub is_integrated: bool,
    pub luid_low: u32,
    pub luid_high: i32,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct SystemHealthReport {
    pub windows_build: u32,
    pub windows_display: String,
    pub needs_agility_sdk: bool,
    pub agility_dll_present: bool,
    pub agility_dll_sha_ok: bool,
    pub agility_cache_ready: bool,
    pub is_uefi: Option<bool>,
    pub motherboard_maker: String,
    pub motherboard_model: String,
    pub rebar_guide_title: String,
    pub rebar_guide_steps: Vec<String>,
    pub total_ram_mb: u64,
    pub avail_ram_mb: u64,
    pub total_commit_mb: u64,
    pub avail_commit_mb: u64,
    pub pagefile_only_mb: u64,
    pub pagefile_system_managed: Option<bool>,
    pub pagefile_ok: bool,
    pub power_scheme_name: String,
    pub power_scheme_guid: String,
    pub power_is_high_or_ultimate: bool,
    pub gpu_preference_set: Option<bool>,
    pub nvidia_present: bool,
    pub is_rtx_40_or_50: bool,
    pub nvidia_driver_version: Option<String>,
    pub nvidia_bar1_total_mb: Option<u64>,
    pub nvidia_bar1_large: Option<bool>,
    pub runtime_gpu_probe_ok: Option<bool>,
    pub runtime_gpu_adapter: Option<String>,
    pub runtime_rebar_heap: Option<bool>,
    pub runtime_gpu_probe_error: Option<String>,
    pub smooth_motion_status: String,
    pub nvidia_rebar_profile_set: Option<bool>,
    pub checked_exes: Vec<String>,
    pub adapters: Vec<GpuAdapterDetail>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActionOutcome {
    pub ok: bool,
    pub message: String,
    pub needs_reboot: bool,
    pub used_uac: bool,
}

fn to_wide_null(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn read_reg_string(root: HKEY, subkey: &str, value_name: &str) -> Option<String> {
    let sub_w = to_wide_null(subkey);
    let val_w = to_wide_null(value_name);
    let mut hkey = HKEY::default();
    // SAFETY: Win32 registry read with valid null-terminated UTF-16 strings.
    unsafe {
        if RegOpenKeyExW(root, PCWSTR(sub_w.as_ptr()), Some(0), KEY_READ, &mut hkey) != ERROR_SUCCESS {
            return None;
        }
        let mut kind = REG_VALUE_TYPE(0);
        let mut bytes = 0u32;
        if RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut kind),
            None,
            Some(&mut bytes),
        ) != ERROR_SUCCESS
            || bytes < 2
        {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u16; (bytes as usize + 1) / 2];
        let res = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        );
        let _ = RegCloseKey(hkey);
        if res != ERROR_SUCCESS {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]).trim().to_owned())
    }
}

fn read_reg_multi_sz(root: HKEY, subkey: &str, value_name: &str) -> Option<Vec<String>> {
    let sub_w = to_wide_null(subkey);
    let val_w = to_wide_null(value_name);
    let mut hkey = HKEY::default();
    // SAFETY: Win32 registry read of REG_MULTI_SZ value.
    unsafe {
        if RegOpenKeyExW(root, PCWSTR(sub_w.as_ptr()), Some(0), KEY_READ, &mut hkey) != ERROR_SUCCESS {
            return None;
        }
        let mut bytes = 0u32;
        if RegQueryValueExW(hkey, PCWSTR(val_w.as_ptr()), None, None, None, Some(&mut bytes))
            != ERROR_SUCCESS
            || bytes < 2
        {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u16; (bytes as usize + 1) / 2];
        let res = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        );
        let _ = RegCloseKey(hkey);
        if res != ERROR_SUCCESS {
            return None;
        }
        let entries = buf
            .split(|&c| c == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf16_lossy(s).trim().to_owned())
            .collect();
        Some(entries)
    }
}

fn write_reg_sz(root: HKEY, subkey: &str, value_name: &str, val: &str) -> Result<(), u32> {
    let sub_w = to_wide_null(subkey);
    let name_w = to_wide_null(value_name);
    let data_w = to_wide_null(val);
    let byte_slice: &[u8] = unsafe {
        std::slice::from_raw_parts(data_w.as_ptr().cast::<u8>(), data_w.len() * 2)
    };
    let mut hkey = HKEY::default();
    // SAFETY: Win32 registry create/write using valid UTF-16 buffers.
    unsafe {
        let st = RegCreateKeyExW(
            root,
            PCWSTR(sub_w.as_ptr()),
            Some(0),
            None,
            Default::default(),
            KEY_WRITE | KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        );
        if st != ERROR_SUCCESS {
            return Err(st.0);
        }
        let wr = RegSetValueExW(hkey, PCWSTR(name_w.as_ptr()), Some(0), REG_SZ, Some(byte_slice));
        let _ = RegCloseKey(hkey);
        if wr != ERROR_SUCCESS {
            return Err(wr.0);
        }
        Ok(())
    }
}

fn write_reg_multi_sz(root: HKEY, subkey: &str, value_name: &str, items: &[String]) -> Result<(), u32> {
    let sub_w = to_wide_null(subkey);
    let name_w = to_wide_null(value_name);
    let mut data_w = Vec::new();
    for item in items {
        data_w.extend(std::ffi::OsStr::new(item).encode_wide());
        data_w.push(0);
    }
    data_w.push(0);
    if data_w.len() == 1 {
        data_w.push(0);
    }
    let byte_slice: &[u8] = unsafe {
        std::slice::from_raw_parts(data_w.as_ptr().cast::<u8>(), data_w.len() * 2)
    };
    let mut hkey = HKEY::default();
    // SAFETY: Win32 registry write of REG_MULTI_SZ using double-null-terminated UTF-16 buffer.
    unsafe {
        let st = RegCreateKeyExW(
            root,
            PCWSTR(sub_w.as_ptr()),
            Some(0),
            None,
            Default::default(),
            KEY_WRITE | KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        );
        if st != ERROR_SUCCESS {
            return Err(st.0);
        }
        let wr = RegSetValueExW(
            hkey,
            PCWSTR(name_w.as_ptr()),
            Some(0),
            REG_MULTI_SZ,
            Some(byte_slice),
        );
        let _ = RegCloseKey(hkey);
        if wr != ERROR_SUCCESS {
            return Err(wr.0);
        }
        Ok(())
    }
}

fn sha256_lower(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(
        hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>(),
    )
}

fn detect_rebar_guide(maker: &str, model: &str) -> (String, Vec<String>) {
    let m = format!("{maker} {model}").to_ascii_lowercase();
    if m.contains("asus") || m.contains("rog") || m.contains("tuf") || m.contains("prime") {
        (
            "Guía BIOS · Placa ASUS".into(),
            vec![
                "1. Pulsa F2 o Supr al arrancar (o usa el botón «Reiniciar en UEFI»).".into(),
                "2. Pulsa F7 para entrar en Modo Avanzado → pestaña Advanced.".into(),
                "3. Entra en PCI Subsystem Settings.".into(),
                "4. Pon Above 4G Decoding = Enabled y Re-Size BAR Support = Auto/Enabled.".into(),
                "5. F10 para guardar y reiniciar (asegúrate de tener CSM Disabled).".into(),
            ],
        )
    } else if m.contains("msi") || m.contains("micro-star") || m.contains("mag") || m.contains("mpg")
    {
        (
            "Guía BIOS · Placa MSI".into(),
            vec![
                "1. Pulsa Supr al encender o entra con «Reiniciar en UEFI».".into(),
                "2. Pulsa F7 (Modo Avanzado) → Settings → Advanced → PCIe/PCI Subsystem Settings.".into(),
                "3. Activa Above 4G Memory / Crypto Currency Mining = Enabled.".into(),
                "4. Activa Re-Size BAR Support = Auto.".into(),
                "5. F10 para guardar y salir.".into(),
            ],
        )
    } else if m.contains("gigabyte") || m.contains("aorus") {
        (
            "Guía BIOS · Placa Gigabyte / AORUS".into(),
            vec![
                "1. Entra en la BIOS (Supr) y pulsa F2 para Modo Avanzado.".into(),
                "2. Ve a Settings → IO Ports.".into(),
                "3. Activa Above 4G Decoding = Enabled.".into(),
                "4. Pon Re-Size BAR Support = Auto.".into(),
                "5. Ve a Boot → desactiva CSM Support → F10 Guardar.".into(),
            ],
        )
    } else if m.contains("asrock") {
        (
            "Guía BIOS · Placa ASRock".into(),
            vec![
                "1. Entra en BIOS con F2 o Supr.".into(),
                "2. Ve a Advanced → Chipset Configuration.".into(),
                "3. Activa Above 4G Decoding = Enabled y C.A.M. (Clever Access Memory) = Enabled.".into(),
                "4. F10 para guardar y reiniciar.".into(),
            ],
        )
    } else if m.contains("lenovo")
        || m.contains("legion")
        || m.contains("acer")
        || m.contains("nitro")
        || m.contains("predator")
        || m.contains("hp")
        || m.contains("omen")
        || m.contains("victus")
        || m.contains("dell")
        || m.contains("alienware")
        || m.contains("razer")
    {
        (
            format!("Guía BIOS · Portátil / OEM ({maker})"),
            vec![
                "En portátiles gaming recientes Resizable BAR suele venir activo de fábrica (o bajo GPU / PCIe Graphics en UEFI).".into(),
                "Comprueba primero si activarlo en el perfil NVIDIA de Xen abajo ya habilita GPU Upload Heaps sin tocar BIOS.".into(),
                "Si sigue en 256 MB, actualiza la BIOS oficial del fabricante o busca «Above 4G Decoding» / «Resizable BAR» en UEFI Advanced.".into(),
            ],
        )
    } else {
        (
            "Guía BIOS · Resizable BAR (Genérica)".into(),
            vec![
                "1. Reinicia en la BIOS UEFI (F2 / Supr al encender).".into(),
                "2. Desactiva CSM (Legacy Boot) si sigue activo (requiere disco GPT/UEFI).".into(),
                "3. Activa Above 4G Decoding = Enabled.".into(),
                "4. Activa Resizable BAR / Smart Access Memory / C.A.M. = Auto o Enabled y guarda (F10).".into(),
            ],
        )
    }
}

fn query_uefi_status() -> Option<bool> {
    let mut ft = Default::default();
    // SAFETY: Win32 firmware query.
    unsafe {
        if GetFirmwareType(&mut ft).is_ok() {
            return Some(ft == FirmwareTypeUefi);
        }
    }
    None
}

fn query_power_scheme() -> (String, String, bool) {
    let Ok(out) = Command::new("powercfg")
        .arg("/getactivescheme")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return ("Desconocido".into(), String::new(), false);
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let guid = text
        .split_whitespace()
        .find(|w| w.len() == 36 && w.chars().filter(|&c| c == '-').count() == 4)
        .unwrap_or("")
        .to_ascii_lowercase();
    let name = text
        .find('(')
        .and_then(|start| {
            text[start + 1..]
                .rfind(')')
                .map(|end| text[start + 1..start + 1 + end].trim().to_owned())
        })
        .unwrap_or_else(|| "Equilibrado / Otro".into());
    let low_name = name.to_ascii_lowercase();
    let is_high = guid == POWER_HIGH_GUID
        || guid == POWER_ULTIMATE_GUID
        || low_name.contains("alto rendimiento")
        || low_name.contains("high performance")
        || low_name.contains("máximo rendimiento")
        || low_name.contains("ultimate performance");
    (name, guid, is_high)
}

fn find_nvidia_smi() -> PathBuf {
    if let Some(sys) = std::env::var_os("SystemRoot").map(PathBuf::from) {
        let p = sys.join("System32").join("nvidia-smi.exe");
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("nvidia-smi")
}

fn query_nvidia_smi() -> (Option<String>, Option<u64>) {
    let smi = find_nvidia_smi();
    let Ok(out) = Command::new(smi)
        .args([
            "--query-gpu=driver_version,pci.bar1.total",
            "--format=csv,noheader,nounits",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return (None, None);
    };
    if !out.status.success() {
        return (None, None);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut best_driver: Option<String> = None;
    let mut best_bar1: Option<u64> = None;
    for line in text.lines() {
        let mut parts = line.split(',').map(str::trim);
        if let Some(drv) = parts.next()
            && !drv.is_empty()
            && best_driver.is_none()
        {
            best_driver = Some(drv.to_owned());
        }
        if let Some(bar_s) = parts.next()
            && let Ok(mb) = bar_s.parse::<u64>()
        {
            best_bar1 = Some(best_bar1.map_or(mb, |prev| prev.max(mb)));
        }
    }
    if best_bar1.is_some() || best_driver.is_some() {
        return (best_driver, best_bar1);
    }
    (None, None)
}

fn query_dxgi_adapters_deduped() -> Vec<GpuAdapterDetail> {
    let mut out = Vec::new();
    let mut seen_luids = BTreeSet::new();
    // SAFETY: DXGI 1.1 adapter enumeration deduped by AdapterLuid.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return out;
    };
    let mut idx = 0u32;
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(idx) } {
        idx += 1;
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 || desc.VendorId == 0x1414 {
            continue;
        }
        if !matches!(desc.VendorId, 0x10DE | 0x1002 | 0x8086) {
            continue;
        }
        let luid_key = (desc.AdapterLuid.HighPart, desc.AdapterLuid.LowPart);
        if !seen_luids.insert(luid_key) {
            continue;
        }
        let end = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..end])
            .trim()
            .to_owned();
        let dedicated_mb = desc.DedicatedVideoMemory as u64 / (1024 * 1024);
        let shared_mb = desc.SharedSystemMemory as u64 / (1024 * 1024);
        let low_name = name.to_ascii_lowercase();
        let is_integrated = desc.VendorId == 0x8086
            || dedicated_mb < 1024
            || (desc.VendorId == 0x1002
                && (low_name.contains("radeon(tm) graphics") || low_name.contains("vega")));
        let vendor_name = match desc.VendorId {
            0x10DE => "NVIDIA",
            0x1002 => "AMD",
            0x8086 => "Intel",
            _ => "Otra",
        }
        .to_owned();

        let (mut budget_mb, mut used_mb) = (0, 0);
        if let Ok(a3) = adapter.cast::<IDXGIAdapter3>() {
            let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            if unsafe { a3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info) }
                .is_ok()
            {
                budget_mb = info.Budget / (1024 * 1024);
                used_mb = info.CurrentUsage / (1024 * 1024);
            } else if unsafe {
                a3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, &mut info)
            }
            .is_ok()
            {
                budget_mb = info.Budget / (1024 * 1024);
                used_mb = info.CurrentUsage / (1024 * 1024);
            }
        }
        out.push(GpuAdapterDetail {
            name,
            vendor_id: desc.VendorId,
            vendor_name,
            dedicated_mb,
            shared_mb,
            budget_mb,
            used_mb,
            is_integrated,
            luid_low: desc.AdapterLuid.LowPart,
            luid_high: desc.AdapterLuid.HighPart,
        });
    }
    out.sort_by_key(|a| (a.is_integrated, std::cmp::Reverse(a.dedicated_mb)));
    out
}

pub fn check_is_rtx_40_or_50(gpu_name: &str) -> bool {
    let upper = gpu_name.to_ascii_uppercase();
    for pat in ["RTX 40", "RTX 50", "RTX40", "RTX50", "ADA", "BLACKWELL"] {
        if upper.contains(pat) {
            return true;
        }
    }
    false
}

// --- Safe NVAPI DRS (always LOAD_LIBRARY_SEARCH_SYSTEM32) ---
type FnQueryInterface = unsafe extern "C" fn(u32) -> *const c_void;
type FnNoArgs = unsafe extern "C" fn() -> i32;
type FnOutHandle = unsafe extern "C" fn(*mut *mut c_void) -> i32;
type FnOneHandle = unsafe extern "C" fn(*mut c_void) -> i32;
type FnFindApp =
    unsafe extern "C" fn(*mut c_void, *mut u16, *mut *mut c_void, *mut u8) -> i32;
type FnFindProfile = unsafe extern "C" fn(*mut c_void, *mut u16, *mut *mut c_void) -> i32;
type FnCreateProfile = unsafe extern "C" fn(*mut c_void, *mut u8, *mut *mut c_void) -> i32;
type FnCreateApp = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut u8) -> i32;
type FnSetSettingEx =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut u8, u32, u32) -> i32;
type FnSetSetting = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut u8) -> i32;
type FnGetSettingEx =
    unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut u8, *mut u32) -> i32;
type FnGetSetting = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut u8) -> i32;

struct NvApiDrs {
    _module: HMODULE,
    qi: FnQueryInterface,
}

impl NvApiDrs {
    fn open() -> Result<Self, String> {
        // SAFETY: LOAD_LIBRARY_SEARCH_SYSTEM32 strictly prevents CWD/application DLL planting.
        let module = unsafe {
            LoadLibraryExW(w!("nvapi64.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
        }
        .map_err(|_| "Driver NVIDIA (nvapi64.dll en System32) no disponible".to_owned())?;
        let proc = unsafe { GetProcAddress(module, PCSTR(c"nvapi_QueryInterface".as_ptr().cast())) };
        let Some(addr) = proc else {
            return Err("nvapi_QueryInterface no encontrado en nvapi64.dll".into());
        };
        // SAFETY: standard NVAPI C-ABI entry point signature.
        let qi: FnQueryInterface = unsafe { std::mem::transmute(addr) };
        let init_ptr = unsafe { qi(NV_ID_INIT) };
        if init_ptr.is_null() {
            return Err("NvAPI_Initialize no disponible".into());
        }
        let init: FnNoArgs = unsafe { std::mem::transmute(init_ptr) };
        let r = unsafe { init() };
        if r != 0 {
            return Err(format!("NvAPI_Initialize devolvió {r}"));
        }
        Ok(Self { _module: module, qi })
    }

    unsafe fn fn_ptr<F: Copy>(&self, id: u32) -> Result<F, String> {
        let p = unsafe { (self.qi)(id) };
        if p.is_null() {
            return Err(format!("Función NVAPI 0x{id:08X} ausente en este driver"));
        }
        Ok(unsafe { std::mem::transmute_copy(&p) })
    }

    fn alloc_struct(size: usize, version: u32) -> Vec<u8> {
        let mut buf = vec![0u8; size];
        let ver_word = (size as u32) | (version << 16);
        buf[0..4].copy_from_slice(&ver_word.to_le_bytes());
        buf
    }

    fn put_utf16_field(dst: &mut [u8], text: &str) {
        let units: Vec<u16> = std::ffi::OsStr::new(text).encode_wide().chain(Some(0)).collect();
        let max_units = dst.len() / 2;
        for (idx, u) in units.into_iter().take(max_units).enumerate() {
            dst[idx * 2..idx * 2 + 2].copy_from_slice(&u.to_le_bytes());
        }
    }

    fn find_or_bind_profile(
        &self,
        session: *mut c_void,
        exe_names: &[String],
        create_missing: bool,
    ) -> Result<Option<*mut c_void>, String> {
        unsafe {
            let find_app: FnFindApp = self.fn_ptr(NV_ID_FIND_APP)?;
            let find_prof: FnFindProfile = self.fn_ptr(NV_ID_FIND_PROFILE)?;

            let mut profile: *mut c_void = std::ptr::null_mut();
            let mut app_buf = Self::alloc_struct(NVDRS_APP_SIZE, 4);
            let mut found_for_any_exe = false;
            for exe in exe_names {
                let mut name_w = to_wide_null(exe);
                let mut prof_candidate = std::ptr::null_mut();
                if find_app(session, name_w.as_mut_ptr(), &mut prof_candidate, app_buf.as_mut_ptr())
                    == 0
                    && !prof_candidate.is_null()
                {
                    profile = prof_candidate;
                    found_for_any_exe = true;
                    break;
                }
            }

            if profile.is_null() {
                let mut pname_w = to_wide_null(PROFILE_NAME);
                let mut prof_candidate = std::ptr::null_mut();
                if find_prof(session, pname_w.as_mut_ptr(), &mut prof_candidate) == 0
                    && !prof_candidate.is_null()
                {
                    profile = prof_candidate;
                } else if !create_missing {
                    return Ok(None);
                } else {
                    let create_prof: FnCreateProfile = self.fn_ptr(NV_ID_CREATE_PROFILE)?;
                    let mut prof_buf = Self::alloc_struct(NVDRS_PROFILE_SIZE, 1);
                    Self::put_utf16_field(&mut prof_buf[4..4 + NVDRS_STR_BYTES], PROFILE_NAME);
                    let r = create_prof(session, prof_buf.as_mut_ptr(), &mut profile);
                    if r != 0 || profile.is_null() {
                        return Err(format!("No se pudo crear el perfil NVIDIA ({r})"));
                    }
                }
            }

            // Ensure every exe variant (xen-runtime.exe, victory.exe) is actually attached to the profile.
            if create_missing || !found_for_any_exe {
                let create_app: FnCreateApp = self.fn_ptr(NV_ID_CREATE_APP)?;
                for exe in exe_names {
                    let mut name_w = to_wide_null(exe);
                    let mut check_prof = std::ptr::null_mut();
                    let mut chk_buf = Self::alloc_struct(NVDRS_APP_SIZE, 4);
                    if find_app(session, name_w.as_mut_ptr(), &mut check_prof, chk_buf.as_mut_ptr())
                        == 0
                    {
                        continue;
                    }
                    if create_missing {
                        let mut new_app = Self::alloc_struct(NVDRS_APP_SIZE, 4);
                        Self::put_utf16_field(&mut new_app[8..8 + NVDRS_STR_BYTES], exe);
                        Self::put_utf16_field(
                            &mut new_app[8 + NVDRS_STR_BYTES..8 + 2 * NVDRS_STR_BYTES],
                            PROFILE_NAME,
                        );
                        let _ = create_app(session, profile, new_app.as_mut_ptr());
                    }
                }
            }
            Ok(Some(profile))
        }
    }

    unsafe fn get_dword(
        &self,
        session: *mut c_void,
        profile: *mut c_void,
        id: u32,
    ) -> Option<u32> {
        let mut setting = Self::alloc_struct(NVDRS_SETTING_SIZE, 1);
        let rc = if let Ok(get_ex) = unsafe { self.fn_ptr::<FnGetSettingEx>(NV_ID_GET_SETTING_EX) }
        {
            let mut extra = 0u32;
            unsafe { get_ex(session, profile, id, setting.as_mut_ptr(), &mut extra) }
        } else if let Ok(get_old) = unsafe { self.fn_ptr::<FnGetSetting>(NV_ID_GET_SETTING) } {
            unsafe { get_old(session, profile, id, setting.as_mut_ptr()) }
        } else {
            return None;
        };
        if rc != 0 {
            return None;
        }
        let bytes: [u8; 4] = setting[NVDRS_CURRENT_VALUE_OFFSET..NVDRS_CURRENT_VALUE_OFFSET + 4]
            .try_into()
            .ok()?;
        Some(u32::from_le_bytes(bytes))
    }

    unsafe fn set_dword(
        &self,
        session: *mut c_void,
        profile: *mut c_void,
        id: u32,
        val: u32,
    ) -> Result<(), i32> {
        let mut setting = Self::alloc_struct(NVDRS_SETTING_SIZE, 1);
        setting[4 + NVDRS_STR_BYTES..8 + NVDRS_STR_BYTES].copy_from_slice(&id.to_le_bytes());
        setting[8 + NVDRS_STR_BYTES..12 + NVDRS_STR_BYTES].copy_from_slice(&0u32.to_le_bytes());
        setting[NVDRS_CURRENT_VALUE_OFFSET..NVDRS_CURRENT_VALUE_OFFSET + 4]
            .copy_from_slice(&val.to_le_bytes());
        let rc = if let Ok(set_ex) = unsafe { self.fn_ptr::<FnSetSettingEx>(NV_ID_SET_SETTING_EX) }
        {
            unsafe { set_ex(session, profile, setting.as_mut_ptr(), 0, 0) }
        } else if let Ok(set_old) = unsafe { self.fn_ptr::<FnSetSetting>(NV_ID_SET_SETTING) } {
            unsafe { set_old(session, profile, setting.as_mut_ptr()) }
        } else {
            return Err(-1);
        };
        if rc == 0 { Ok(()) } else { Err(rc) }
    }

    fn with_session<T>(
        &self,
        f: impl FnOnce(*mut c_void) -> Result<T, (i32, String)>,
    ) -> Result<T, (i32, String)> {
        unsafe {
            let create_sess: FnOutHandle = self
                .fn_ptr(NV_ID_CREATE_SESSION)
                .map_err(|e| (-1, e))?;
            let load_settings: FnOneHandle = self
                .fn_ptr(NV_ID_LOAD_SETTINGS)
                .map_err(|e| (-1, e))?;
            let destroy_sess: FnOneHandle = self
                .fn_ptr(NV_ID_DESTROY_SESSION)
                .map_err(|e| (-1, e))?;
            let mut session: *mut c_void = std::ptr::null_mut();
            let r = create_sess(&mut session);
            if r != 0 || session.is_null() {
                return Err((r, format!("No se pudo abrir sesión NVAPI ({r})")));
            }
            let load_r = load_settings(session);
            if load_r != 0 {
                let _ = destroy_sess(session);
                return Err((load_r, format!("No se pudieron cargar ajustes NVIDIA ({load_r})")));
            }
            let res = f(session);
            let _ = destroy_sess(session);
            res
        }
    }
}

fn normalize_drs_exe_names(exe_paths: &[String]) -> Vec<String> {
    let mut names = BTreeSet::new();
    for p in exe_paths {
        if let Some(fname) = Path::new(p.trim()).file_name().and_then(|s| s.to_str())
            && !fname.is_empty()
        {
            names.insert(fname.to_owned());
        }
    }
    names.insert("xen-runtime.exe".to_owned());
    names.insert("victory.exe".to_owned());
    names.into_iter().collect()
}

pub fn query_nvapi_profile_state(exe_paths: &[String]) -> (String, Option<bool>) {
    let Ok(nv) = NvApiDrs::open() else {
        return ("no_driver".into(), None);
    };
    let exes = normalize_drs_exe_names(exe_paths);
    let Ok((sm, rb)) = nv.with_session(|session| {
        let profile = nv
            .find_or_bind_profile(session, &exes, false)
            .map_err(|e| (-1, e))?;
        let Some(p) = profile else {
            return Ok(("not_set".to_owned(), Some(false)));
        };
        unsafe {
            let sm = match nv.get_dword(session, p, DRS_SMOOTH_MOTION_ENABLE) {
                Some(1) => "on".to_owned(),
                Some(0) => "off".to_owned(),
                _ => "not_set".to_owned(),
            };
            let rb = nv.get_dword(session, p, DRS_REBAR_ENABLE) == Some(1);
            Ok((sm, Some(rb)))
        }
    }) else {
        return ("unknown".into(), None);
    };
    (sm, rb)
}

fn write_drs_settings_direct(
    exe_paths: &[String],
    mode: &str,
) -> Result<(), (i32, String)> {
    let nv = NvApiDrs::open().map_err(|e| (-1, e))?;
    let exes = normalize_drs_exe_names(exe_paths);
    nv.with_session(|session| {
        let enable = mode.ends_with("-on");
        let Some(profile) = nv
            .find_or_bind_profile(session, &exes, enable)
            .map_err(|e| (-1, e))?
        else {
            return Ok(());
        };
        unsafe {
            if mode.starts_with("smooth-") {
                nv.set_dword(session, profile, DRS_SMOOTH_MOTION_ENABLE, u32::from(enable))
                    .map_err(|rc| (rc, format!("Smooth Motion rechazado ({rc})")))?;
                if enable {
                    let _ = nv.set_dword(session, profile, DRS_SMOOTH_MOTION_APIS, 1);
                }
            } else {
                nv.set_dword(session, profile, DRS_REBAR_ENABLE, u32::from(enable))
                    .map_err(|rc| (rc, format!("rBAR - Enable rechazado ({rc})")))?;
                let _ = nv.set_dword(
                    session,
                    profile,
                    DRS_REBAR_ENABLE_V2,
                    if enable { 2 } else { 0 },
                );
                if enable {
                    let _ = nv.set_dword(session, profile, DRS_REBAR_OPTIONS, 1);
                }
            }
            let save: FnOneHandle = nv.fn_ptr(NV_ID_SAVE_SETTINGS).map_err(|e| (-1, e))?;
            let rc = save(session);
            if rc != 0 {
                return Err((rc, format!("NvAPI_DRS_SaveSettings rechazado ({rc})")));
            }
            Ok(())
        }
    })
}

fn run_self_elevated(args: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("No se pudo resolver current_exe: {e}"))?;
    let exe_w = to_wide_null(&exe.to_string_lossy());
    let args_w = to_wide_null(args);
    // SAFETY: clean Win32 ShellExecuteW("runas") launching our own signed binary with CLI args.
    let h = unsafe {
        ShellExecuteW(
            None,
            w!("runas"),
            PCWSTR(exe_w.as_ptr()),
            PCWSTR(args_w.as_ptr()),
            None,
            SW_HIDE,
        )
    };
    if (h.0 as isize) <= 32 {
        return Err("Permiso de administrador cancelado o denegado por UAC".into());
    }
    Ok(())
}

pub fn set_smooth_motion(exe_paths: &[String], enable: bool) -> ActionOutcome {
    let mode = if enable { "smooth-on" } else { "smooth-off" };
    match write_drs_settings_direct(exe_paths, mode) {
        Ok(()) => ActionOutcome {
            ok: true,
            message: if enable {
                "NVIDIA Smooth Motion activado para Xen Runtime (D3D12).".into()
            } else {
                "NVIDIA Smooth Motion desactivado para Xen Runtime.".into()
            },
            needs_reboot: false,
            used_uac: false,
        },
        Err((-137, _)) => {
            let names = normalize_drs_exe_names(exe_paths).join(",");
            match run_self_elevated(&format!("--xen-elevated {mode} {names}")) {
                Ok(()) => {
                    std::thread::sleep(std::time::Duration::from_millis(800));
                    ActionOutcome {
                        ok: true,
                        message: "Solicitud enviada con elevación UAC para Smooth Motion.".into(),
                        needs_reboot: false,
                        used_uac: true,
                    }
                }
                Err(e) => ActionOutcome {
                    ok: false,
                    message: e,
                    needs_reboot: false,
                    used_uac: false,
                },
            }
        }
        Err((_, e)) => ActionOutcome {
            ok: false,
            message: e,
            needs_reboot: false,
            used_uac: false,
        },
    }
}

pub fn set_nvidia_rebar(exe_paths: &[String], enable: bool) -> ActionOutcome {
    let mode = if enable { "rebar-on" } else { "rebar-off" };
    match write_drs_settings_direct(exe_paths, mode) {
        Ok(()) => ActionOutcome {
            ok: true,
            message: if enable {
                "Perfil NVIDIA Resizable BAR activado para Xen Runtime.".into()
            } else {
                "Perfil NVIDIA Resizable BAR desactivado para Xen Runtime.".into()
            },
            needs_reboot: false,
            used_uac: false,
        },
        Err((-137, _)) => {
            let names = normalize_drs_exe_names(exe_paths).join(",");
            match run_self_elevated(&format!("--xen-elevated {mode} {names}")) {
                Ok(()) => {
                    std::thread::sleep(std::time::Duration::from_millis(900));
                    ActionOutcome {
                        ok: true,
                        message: "Perfil NVIDIA Resizable BAR aplicado con elevación UAC.".into(),
                        needs_reboot: false,
                        used_uac: true,
                    }
                }
                Err(e) => ActionOutcome {
                    ok: false,
                    message: e,
                    needs_reboot: false,
                    used_uac: false,
                },
            }
        }
        Err((_, e)) => ActionOutcome {
            ok: false,
            message: e,
            needs_reboot: false,
            used_uac: false,
        },
    }
}

pub fn set_high_performance_power() -> ActionOutcome {
    let r_ult = Command::new("powercfg")
        .args(["/setactive", POWER_ULTIMATE_GUID])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let ok_plan = r_ult.is_ok_and(|s| s.success())
        || Command::new("powercfg")
            .args(["/setactive", POWER_HIGH_GUID])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .is_ok_and(|s| s.success());
    let _ = Command::new("powercfg")
        .args(["/overlaysetactive", POWER_OVERLAY_BEST_PERF])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let (name, _, now_high) = query_power_scheme();
    if ok_plan || now_high {
        ActionOutcome {
            ok: true,
            message: format!("Plan de energía configurado: {name} + Best Performance."),
            needs_reboot: false,
            used_uac: false,
        }
    } else {
        ActionOutcome {
            ok: false,
            message: "No se pudo cambiar automáticamente (Modern Standby / bloqueo OEM); pon Windows en 'Mejor rendimiento' en Configuración → Energía.".into(),
            needs_reboot: false,
            used_uac: false,
        }
    }
}

pub fn set_windows_gpu_preference(exe_paths: &[String]) -> ActionOutcome {
    let mut updated = 0usize;
    for exe in exe_paths {
        let clean = exe.trim();
        if clean.is_empty() {
            continue;
        }
        if write_reg_sz(
            HKEY_CURRENT_USER,
            r"Software\Microsoft\DirectX\UserGpuPreferences",
            clean,
            "GpuPreference=2;",
        )
        .is_ok()
        {
            updated += 1;
        }
    }
    if updated > 0 {
        ActionOutcome {
            ok: true,
            message: format!("Windows asignado a Alto rendimiento (GPU dedicada) para {updated} ejecutable(s)."),
            needs_reboot: false,
            used_uac: false,
        }
    } else {
        ActionOutcome {
            ok: false,
            message: "No hay ejecutables válidos para registrar en Preferencias de GPU.".into(),
            needs_reboot: false,
            used_uac: false,
        }
    }
}

pub fn set_pagefile_recommended(min_mb: u32, max_mb: u32) -> ActionOutcome {
    let min_c = min_mb.clamp(4096, 131_072);
    let max_c = max_mb.max(min_c).clamp(4096, 196_608);
    let sys_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let entry = format!("{sys_drive}\\pagefile.sys {min_c} {max_c}");
    match write_reg_multi_sz(
        HKEY_LOCAL_MACHINE,
        r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management",
        "PagingFiles",
        &[entry],
    ) {
        Ok(()) => ActionOutcome {
            ok: true,
            message: format!("Archivo de paginación fijado en {min_c}–{max_c} MB en {sys_drive}. Reinicia para aplicar."),
            needs_reboot: true,
            used_uac: false,
        },
        Err(5) => match run_self_elevated(&format!("--xen-elevated pagefile {min_c} {max_c}")) {
            Ok(()) => {
                std::thread::sleep(std::time::Duration::from_millis(800));
                ActionOutcome {
                    ok: true,
                    message: format!("Archivo de paginación ({min_c}–{max_c} MB) actualizado con UAC. Reinicia Windows para aplicar."),
                    needs_reboot: true,
                    used_uac: true,
                }
            }
            Err(e) => ActionOutcome {
                ok: false,
                message: e,
                needs_reboot: false,
                used_uac: false,
            },
        },
        Err(code) => ActionOutcome {
            ok: false,
            message: format!("No se pudo escribir PagingFiles en el Registro (código Win32 {code})."),
            needs_reboot: false,
            used_uac: false,
        },
    }
}

pub fn reboot_to_uefi_firmware() -> ActionOutcome {
    match Command::new("shutdown")
        .args(["/r", "/fw", "/t", "5"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(o) if o.status.success() => ActionOutcome {
            ok: true,
            message: "Windows reiniciará en la BIOS UEFI en 5 segundos.".into(),
            needs_reboot: true,
            used_uac: false,
        },
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr).trim().to_owned();
            if err.contains("740") || err.to_ascii_lowercase().contains("privilege") || o.status.code() == Some(5) {
                match run_self_elevated("--xen-elevated reboot-fw") {
                    Ok(()) => ActionOutcome {
                        ok: true,
                        message: "Reinicio hacia BIOS UEFI programado (5 s).".into(),
                        needs_reboot: true,
                        used_uac: true,
                    },
                    Err(e) => ActionOutcome {
                        ok: false,
                        message: e,
                        needs_reboot: false,
                        used_uac: false,
                    },
                }
            } else {
                ActionOutcome {
                    ok: false,
                    message: format!("El firmware no aceptó /fw directo ({err}); reinicia pulsando Mayús + Reiniciar o F2/Supr al encender."),
                    needs_reboot: false,
                    used_uac: false,
                }
            }
        }
        Err(e) => ActionOutcome {
            ok: false,
            message: format!("Error ejecutando shutdown /fw: {e}"),
            needs_reboot: false,
            used_uac: false,
        },
    }
}

pub fn agility_cache_path(home: &Path) -> PathBuf {
    home.join("agility").join("D3D12Core.dll")
}

pub fn find_verified_agility_dll(home: &Path, exe_paths: &[String]) -> Option<PathBuf> {
    let cached = agility_cache_path(home);
    if cached.is_file() && sha256_lower(&cached).as_deref() == Some(AGILITY_SHA256) {
        return Some(cached);
    }
    for exe in exe_paths {
        if let Some(dir) = Path::new(exe).parent() {
            let dll = dir.join("D3D12").join("D3D12Core.dll");
            if dll.is_file() && sha256_lower(&dll).as_deref() == Some(AGILITY_SHA256) {
                let _ = fs::create_dir_all(cached.parent().unwrap_or(home));
                let _ = fs::copy(&dll, &cached);
                return Some(dll);
            }
        }
    }
    None
}

/// Ensures D3D12\D3D12Core.dll (verified SHA-256) sits beside each runtime exe.
/// Copies from local cache first; only fetches Microsoft NuGet 1.620.2 if not present locally and requested.
pub fn install_agility_sdk(home: &Path, exe_paths: &[String], allow_download: bool) -> ActionOutcome {
    let cached = agility_cache_path(home);
    let src_dll = if let Some(found) = find_verified_agility_dll(home, exe_paths) {
        found
    } else if allow_download {
        let tmp_dir = home.join("agility").join("tmp-dl");
        let _ = fs::remove_dir_all(&tmp_dir);
        if let Err(e) = fs::create_dir_all(&tmp_dir) {
            return ActionOutcome {
                ok: false,
                message: format!("Error preparando caché Agility SDK: {e}"),
                needs_reboot: false,
                used_uac: false,
            };
        }
        let nupkg = tmp_dir.join("agility.nupkg");
        let url = format!(
            "https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/{AGILITY_VERSION}/microsoft.direct3d.d3d12.{AGILITY_VERSION}.nupkg"
        );
        let curl = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .map(|r| r.join("System32").join("curl.exe"))
            .filter(|p| p.is_file())
            .unwrap_or_else(|| PathBuf::from("curl.exe"));
        let status = Command::new(curl)
            .args(["-fsSL", "--retry", "2", "-o"])
            .arg(&nupkg)
            .arg(&url)
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        if !status.is_ok_and(|s| s.success()) || !nupkg.is_file() {
            let _ = fs::remove_dir_all(&tmp_dir);
            return ActionOutcome {
                ok: false,
                message: "No se pudo descargar Microsoft.Direct3D.D3D12 desde NuGet (comprueba tu conexión).".into(),
                needs_reboot: false,
                used_uac: false,
            };
        }
        let Ok(file) = File::open(&nupkg) else {
            let _ = fs::remove_dir_all(&tmp_dir);
            return ActionOutcome {
                ok: false,
                message: "No se pudo abrir el paquete descargado de Agility SDK.".into(),
                needs_reboot: false,
                used_uac: false,
            };
        };
        let part = cached.with_extension("dll.part");
        let extracted = {
            let mut archive = match zip::ZipArchive::new(file) {
                Ok(a) => a,
                Err(e) => {
                    let _ = fs::remove_dir_all(&tmp_dir);
                    return ActionOutcome {
                        ok: false,
                        message: format!("Paquete Agility inválido: {e}"),
                        needs_reboot: false,
                        used_uac: false,
                    };
                }
            };
            let Ok(mut entry) = archive.by_name("build/native/bin/x64/D3D12Core.dll") else {
                drop(archive);
                let _ = fs::remove_dir_all(&tmp_dir);
                return ActionOutcome {
                    ok: false,
                    message: "El paquete NuGet no contiene build/native/bin/x64/D3D12Core.dll.".into(),
                    needs_reboot: false,
                    used_uac: false,
                };
            };
            File::create(&part)
                .ok()
                .and_then(|mut out| std::io::copy(&mut entry, &mut out).ok())
                .is_some()
        };
        let _ = fs::remove_dir_all(&tmp_dir);
        if !extracted {
            let _ = fs::remove_file(&part);
            return ActionOutcome {
                ok: false,
                message: "Error extrayendo D3D12Core.dll del paquete Agility SDK.".into(),
                needs_reboot: false,
                used_uac: false,
            };
        }
        if sha256_lower(&part).as_deref() != Some(AGILITY_SHA256) {
            let _ = fs::remove_file(&part);
            return ActionOutcome {
                ok: false,
                message: "Error de integridad SHA-256 al verificar D3D12Core.dll; descarga descartada.".into(),
                needs_reboot: false,
                used_uac: false,
            };
        }
        let _ = fs::rename(&part, &cached);
        cached.clone()
    } else {
        return ActionOutcome {
            ok: false,
            message: "D3D12Core.dll no está en caché local.".into(),
            needs_reboot: false,
            used_uac: false,
        };
    };

    let mut placed = 0usize;
    for exe in exe_paths {
        let ep = Path::new(exe);
        let Some(dir) = ep.parent() else { continue };
        let d3d_dir = dir.join("D3D12");
        let target = d3d_dir.join("D3D12Core.dll");
        if target.is_file() && sha256_lower(&target).as_deref() == Some(AGILITY_SHA256) {
            placed += 1;
            continue;
        }
        if fs::create_dir_all(&d3d_dir).is_ok() && fs::copy(&src_dll, &target).is_ok() {
            placed += 1;
        }
    }

    ActionOutcome {
        ok: placed > 0,
        message: format!("D3D12 Agility SDK ({AGILITY_VERSION}) verificado y colocado junto a {placed} ejecutable(s)."),
        needs_reboot: false,
        used_uac: false,
    }
}

pub fn probe_runtime_gpu_command(exe_path: &Path) -> (Option<bool>, Option<String>, Option<bool>, Option<String>) {
    if !exe_path.is_file() {
        return (None, None, None, None);
    }
    let Ok(out) = Command::new(exe_path)
        .arg("gpu")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return (Some(false), None, None, Some("No se pudo iniciar `gpu`".into()));
    };
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let mut device_ok = None;
    let mut adapter = None;
    let mut rebar = None;
    let mut err = None;
    for line in text.lines() {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("device=") {
            device_ok = Some(v == "ok");
        } else if let Some(v) = t.strip_prefix("adapter=") {
            adapter = Some(v.to_owned());
        } else if let Some(v) = t.strip_prefix("gpu_upload_heap=") {
            rebar = Some(v == "true");
        } else if let Some(v) = t.strip_prefix("error=") {
            err = Some(v.to_owned());
        }
    }
    (device_ok, adapter, rebar, err)
}

pub fn get_system_health(
    home: &Path,
    exe_paths: &[String],
    supports_gpu_cmd: bool,
) -> SystemHealthReport {
    let build_str = read_reg_string(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "CurrentBuildNumber",
    )
    .unwrap_or_default();
    let windows_build = build_str.parse::<u32>().unwrap_or(0);
    let display_ver = read_reg_string(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "DisplayVersion",
    )
    .unwrap_or_default();
    let windows_display = if windows_build >= 22000 {
        format!("Windows 11 {display_ver} (Build {windows_build})").trim().to_owned()
    } else if windows_build > 0 {
        format!("Windows 10 {display_ver} (Build {windows_build})").trim().to_owned()
    } else {
        "Windows".into()
    };
    let needs_agility_sdk = windows_build > 0 && windows_build < 22000;

    let mut agility_dll_present = !exe_paths.is_empty();
    let mut agility_dll_sha_ok = !exe_paths.is_empty();
    for exe in exe_paths {
        if let Some(dir) = Path::new(exe).parent() {
            let dll = dir.join("D3D12").join("D3D12Core.dll");
            if !dll.is_file() {
                agility_dll_present = false;
                agility_dll_sha_ok = false;
            } else if sha256_lower(&dll).as_deref() != Some(AGILITY_SHA256) {
                agility_dll_sha_ok = false;
            }
        }
    }
    let agility_cache_ready = agility_cache_path(home).is_file()
        && sha256_lower(&agility_cache_path(home)).as_deref() == Some(AGILITY_SHA256);

    let is_uefi = query_uefi_status();
    let maker = read_reg_string(
        HKEY_LOCAL_MACHINE,
        r"HARDWARE\DESCRIPTION\System\BIOS",
        "BaseBoardManufacturer",
    )
    .filter(|s| !s.is_empty())
    .or_else(|| {
        read_reg_string(
            HKEY_LOCAL_MACHINE,
            r"HARDWARE\DESCRIPTION\System\BIOS",
            "SystemManufacturer",
        )
    })
    .unwrap_or_else(|| "PC".into());
    let model = read_reg_string(
        HKEY_LOCAL_MACHINE,
        r"HARDWARE\DESCRIPTION\System\BIOS",
        "BaseBoardProduct",
    )
    .filter(|s| !s.is_empty())
    .or_else(|| {
        read_reg_string(
            HKEY_LOCAL_MACHINE,
            r"HARDWARE\DESCRIPTION\System\BIOS",
            "SystemProductName",
        )
    })
    .unwrap_or_default();
    let (rebar_guide_title, rebar_guide_steps) = detect_rebar_guide(&maker, &model);

    let mut mem = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: sized MEMORYSTATUSEX passed to Win32 GlobalMemoryStatusEx.
    let (total_ram_mb, avail_ram_mb, total_commit_mb, avail_commit_mb) =
        if unsafe { GlobalMemoryStatusEx(&mut mem) }.is_ok() {
            (
                mem.ullTotalPhys / (1024 * 1024),
                mem.ullAvailPhys / (1024 * 1024),
                mem.ullTotalPageFile / (1024 * 1024),
                mem.ullAvailPageFile / (1024 * 1024),
            )
        } else {
            (0, 0, 0, 0)
        };
    let pagefile_only_mb = total_commit_mb.saturating_sub(total_ram_mb);
    let pagefile_system_managed = read_reg_multi_sz(
        HKEY_LOCAL_MACHINE,
        r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management",
        "PagingFiles",
    )
    .map(|entries| {
        entries.iter().any(|e| {
            let parts: Vec<&str> = e.split_whitespace().collect();
            parts.len() >= 3 && parts[1] == "0" && parts[2] == "0"
        })
    });
    let pagefile_ok = total_ram_mb >= 48 * 1024
        || pagefile_only_mb >= 24_000
        || (pagefile_system_managed == Some(true) && total_commit_mb >= 36_000);

    let (power_scheme_name, power_scheme_guid, power_is_high_or_ultimate) = query_power_scheme();
    let gpu_preference_set = exe_paths.first().map(|exe| {
        read_reg_string(
            HKEY_CURRENT_USER,
            r"Software\Microsoft\DirectX\UserGpuPreferences",
            exe.trim(),
        )
        .is_some_and(|v| v.contains("GpuPreference=2"))
    });

    let adapters = query_dxgi_adapters_deduped();
    let nvidia_gpu = adapters.iter().find(|a| a.vendor_id == 0x10DE);
    let nvidia_present = nvidia_gpu.is_some();
    let is_rtx_40_or_50 = nvidia_gpu.is_some_and(|a| check_is_rtx_40_or_50(&a.name));
    let (nvidia_driver_version, nvidia_bar1_total_mb) = if nvidia_present {
        query_nvidia_smi()
    } else {
        (None, None)
    };
    let nvidia_bar1_large = nvidia_bar1_total_mb.map(|mb| mb >= 1024);

    let (runtime_gpu_probe_ok, runtime_gpu_adapter, runtime_rebar_heap, runtime_gpu_probe_error) =
        if supports_gpu_cmd {
            exe_paths
                .first()
                .map(|p| probe_runtime_gpu_command(Path::new(p)))
                .unwrap_or((None, None, None, None))
        } else {
            (None, None, None, None)
        };

    let (smooth_motion_status, nvidia_rebar_profile_set) = if nvidia_present {
        query_nvapi_profile_state(exe_paths)
    } else {
        ("no_driver".into(), None)
    };

    SystemHealthReport {
        windows_build,
        windows_display,
        needs_agility_sdk,
        agility_dll_present,
        agility_dll_sha_ok,
        agility_cache_ready,
        is_uefi,
        motherboard_maker: maker,
        motherboard_model: model,
        rebar_guide_title,
        rebar_guide_steps,
        total_ram_mb,
        avail_ram_mb,
        total_commit_mb,
        avail_commit_mb,
        pagefile_only_mb,
        pagefile_system_managed,
        pagefile_ok,
        power_scheme_name,
        power_scheme_guid,
        power_is_high_or_ultimate,
        gpu_preference_set,
        nvidia_present,
        is_rtx_40_or_50,
        nvidia_driver_version,
        nvidia_bar1_total_mb,
        nvidia_bar1_large,
        runtime_gpu_probe_ok,
        runtime_gpu_adapter,
        runtime_rebar_heap,
        runtime_gpu_probe_error,
        smooth_motion_status,
        nvidia_rebar_profile_set,
        checked_exes: exe_paths.to_vec(),
        adapters,
    }
}

/// Handles `--xen-elevated <mode> <arg>` when spawned with UAC RunAs, returning true to exit immediately.
pub fn handle_elevated_cli_if_present() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) != Some("--xen-elevated") {
        return None;
    }
    let op = args.get(2).map(String::as_str).unwrap_or("");
    let code = match op {
        "smooth-on" | "smooth-off" | "rebar-on" | "rebar-off" => {
            let exes: Vec<String> = args
                .get(3)
                .map(|s| s.split(',').map(|x| x.trim().to_owned()).filter(|x| !x.is_empty()).collect())
                .unwrap_or_default();
            if write_drs_settings_direct(&exes, op).is_ok() { 0 } else { 1 }
        }
        "pagefile" => {
            let min_mb = args.get(3).and_then(|s| s.parse::<u32>().ok()).unwrap_or(24576);
            let max_mb = args.get(4).and_then(|s| s.parse::<u32>().ok()).unwrap_or(36864);
            let sys_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
            let entry = format!("{sys_drive}\\pagefile.sys {min_mb} {max_mb}");
            if write_reg_multi_sz(
                HKEY_LOCAL_MACHINE,
                r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management",
                "PagingFiles",
                &[entry],
            )
            .is_ok()
            {
                0
            } else {
                1
            }
        }
        "reboot-fw" => {
            let ok = Command::new("shutdown")
                .args(["/r", "/fw", "/t", "5"])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .is_ok_and(|s| s.success());
            if ok { 0 } else { 1 }
        }
        _ => 2,
    };
    Some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebar_guide_matches_major_board_makers() {
        let (title, steps) = detect_rebar_guide("ASUSTeK COMPUTER INC.", "ROG STRIX B650E");
        assert!(title.contains("ASUS"));
        assert!(steps.len() >= 4);
        assert!(check_is_rtx_40_or_50("NVIDIA GeForce RTX 4060"));
        assert!(check_is_rtx_40_or_50("NVIDIA GeForce RTX 5070 Ti Laptop GPU"));
        assert!(!check_is_rtx_40_or_50("NVIDIA GeForce RTX 3060"));
    }
}
