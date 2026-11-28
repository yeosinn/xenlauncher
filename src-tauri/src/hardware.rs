use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct GpuInfo {
    pub name: String,
    pub vendor_id: u32,
    pub vendor_name: String,
    pub wave_hint: String,
    pub dedicated_vram_mb: u64,
    pub budget_vram_mb: u64,
    pub used_vram_mb: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct HardwareInfo {
    pub total_ram_mb: u64,
    pub avail_ram_mb: u64,
    pub logical_cpus: usize,
    pub gpus: Vec<GpuInfo>,
    pub primary_gpu: Option<GpuInfo>,
    pub advisory_preset_id: String,
    pub advisory_reason: String,
}

pub fn vendor_label(vendor_id: u32) -> (&'static str, &'static str) {
    match vendor_id {
        0x10DE => ("NVIDIA", "Wave32"),
        0x1002 => ("AMD", "Wave64 / RDNA Wave32"),
        0x8086 => ("Intel", "Wave16/32"),
        _ => ("Desconocida", "Desconocida"),
    }
}

pub fn advise_preset(total_ram_mb: u64, gpu: Option<&GpuInfo>) -> (&'static str, String) {
    let vram_mb = gpu.map_or(0, |g| g.dedicated_vram_mb);
    let vendor_id = gpu.map_or(0, |g| g.vendor_id);

    if vendor_id == 0x1002 {
        return (
            "amd-desktop",
            "GPU AMD detectada (Wave64/Wave32 nativo)".to_owned(),
        );
    }
    if vram_mb > 0 && vram_mb <= 9216 && total_ram_mb <= 18_432 {
        return (
            "rtx3060-8gb-16ram",
            format!(
                "VRAM ~{} GB + {} GB RAM: sugiere perfil contenido (1400/896 MB, 3 workers)",
                (vram_mb + 512) / 1024,
                (total_ram_mb + 512) / 1024
            ),
        );
    }
    if vram_mb > 0 && vram_mb <= 9216 {
        return (
            "rtx4060-8gb",
            format!(
                "VRAM ~{} GB + RAM amplia ({} GB)",
                (vram_mb + 512) / 1024,
                (total_ram_mb + 512) / 1024
            ),
        );
    }
    (
        "high-vram",
        format!(
            "Hardware holgado ({} GB VRAM / {} GB RAM)",
            (vram_mb + 512) / 1024,
            (total_ram_mb + 512) / 1024
        ),
    )
}

pub fn probe_hardware() -> HardwareInfo {
    let (total_ram_mb, avail_ram_mb) = query_ram_mb();
    let logical_cpus = std::thread::available_parallelism().map_or(4, std::num::NonZeroUsize::get);
    let gpus = query_dxgi_gpus();
    let primary_gpu = gpus.first().cloned();
    let (advisory_preset_id, advisory_reason) = advise_preset(total_ram_mb, primary_gpu.as_ref());

    HardwareInfo {
        total_ram_mb,
        avail_ram_mb,
        logical_cpus,
        gpus,
        primary_gpu,
        advisory_preset_id: advisory_preset_id.to_owned(),
        advisory_reason,
    }
}

fn query_ram_mb() -> (u64, u64) {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut mem = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: sized MEMORYSTATUSEX struct passed to standard Win32 API.
    let ok = unsafe { GlobalMemoryStatusEx(&mut mem) }.is_ok();
    if ok {
        (mem.ullTotalPhys / (1024 * 1024), mem.ullAvailPhys / (1024 * 1024))
    } else {
        (0, 0)
    }
}

fn query_dxgi_gpus() -> Vec<GpuInfo> {
    use std::collections::BTreeSet;
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
        DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3,
        IDXGIFactory1,
    };
    use windows_core::Interface;

    let mut out: Vec<(bool, GpuInfo)> = Vec::new();
    let mut seen_luids = BTreeSet::new();
    // SAFETY: creating DXGI factory and enumerating hardware adapters deduped by LUID.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return Vec::new();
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
        if !seen_luids.insert((desc.AdapterLuid.HighPart, desc.AdapterLuid.LowPart)) {
            continue;
        }
        let name_end = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..name_end]).trim().to_owned();
        let (vendor_name, wave_hint) = vendor_label(desc.VendorId);
        let dedicated_vram_mb = desc.DedicatedVideoMemory as u64 / (1024 * 1024);
        let low = name.to_ascii_lowercase();
        let is_integrated = desc.VendorId == 0x8086
            || dedicated_vram_mb < 1024
            || (desc.VendorId == 0x1002
                && (low.contains("radeon(tm) graphics") || low.contains("vega")));

        let (mut budget_mb, mut used_mb) = (0u64, 0u64);
        if let Ok(a3) = adapter.cast::<IDXGIAdapter3>() {
            let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            if unsafe { a3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info) }.is_ok() {
                budget_mb = info.Budget / (1024 * 1024);
                used_mb = info.CurrentUsage / (1024 * 1024);
            }
        }

        out.push((
            is_integrated,
            GpuInfo {
                name,
                vendor_id: desc.VendorId,
                vendor_name: vendor_name.to_owned(),
                wave_hint: wave_hint.to_owned(),
                dedicated_vram_mb,
                budget_vram_mb: budget_mb,
                used_vram_mb: used_mb,
            },
        ));
    }
    // Prefer discrete GPUs before integrated graphics so primary_gpu picks e.g. RTX over Ryzen iGPU.
    out.sort_by_key(|(is_igpu, info)| (*is_igpu, std::cmp::Reverse(info.dedicated_vram_mb)));
    out.into_iter().map(|(_, g)| g).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_probe_reads_real_system_and_advises_presets() {
        let info = probe_hardware();
        assert!(info.total_ram_mb > 0);
        assert!(info.logical_cpus >= 1);

        let gpu8 = GpuInfo {
            name: "NVIDIA GeForce RTX 3060".into(),
            vendor_id: 0x10DE,
            vendor_name: "NVIDIA".into(),
            wave_hint: "Wave32".into(),
            dedicated_vram_mb: 8192,
            budget_vram_mb: 7200,
            used_vram_mb: 1200,
        };
        assert_eq!(advise_preset(16 * 1024, Some(&gpu8)).0, "rtx3060-8gb-16ram");
        assert_eq!(advise_preset(64 * 1024, Some(&gpu8)).0, "rtx4060-8gb");
    }
}
