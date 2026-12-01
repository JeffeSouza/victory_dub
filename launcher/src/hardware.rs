use serde::Serialize;
use std::collections::HashSet;
use std::process::Command;
use sysinfo::System;
use winreg::RegKey;
use winreg::enums::*;

#[derive(Debug, Clone, Serialize)]
pub struct HardwareInfo {
    pub cpu: String,
    pub threads: usize,
    pub gpu: String,
    pub gpu_gen: String,
    pub vram_gb: u64,
    pub ram_gb: u64,
    pub os_name: String,
    pub os_build: String,
    pub screen_width: u32,
    pub screen_height: u32,
    pub is_ultrawide: bool,
    pub warning: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct HkidStatus {
    pub stale_count: usize,
    pub total_victory_count: usize,
    pub cleaned: usize,
    pub snipping_restarted: bool,
}

pub fn detect_hardware() -> HardwareInfo {
    let mut sys_opt = System::new().ok();
    if let Some(sys) = sys_opt.as_mut() {
        sys.refresh_memory();
        sys.refresh_cpu_list(sysinfo::CpuRefreshKind::nothing());
    }

    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or_else(|_| sys_opt.as_ref().map(|s| s.cpus().len()).unwrap_or(1).max(1));

    let ram_bytes = sys_opt.as_ref().map(|s| s.total_memory()).unwrap_or(0);
    let ram_gb = ((ram_bytes as f64) / (1024.0 * 1024.0 * 1024.0)).round() as u64;

    let cpu = read_cpu_name().unwrap_or_else(|| "Unknown CPU".to_string());
    let (gpu, vram_bytes) = read_primary_amd_gpu();
    let vram_gb = ((vram_bytes as f64) / (1024.0 * 1024.0 * 1024.0)).round() as u64;

    let gpu_gen = detect_rdna_gen(&gpu).to_string();
    let mut warnings = Vec::new();
    if vram_gb == 0 {
        warnings.push("VRAM nao detectada no registro; Auto usara Low");
    }
    if gpu_gen == "Unknown" {
        warnings.push("GPU AMD RX 6000+ nao reconhecida");
    }

    let (os_name, os_build) = read_windows_version();
    let (screen_width, screen_height) = read_primary_screen_size();
    let is_ultrawide = screen_height > 0 && (screen_width as f64 / screen_height as f64) > 1.85;

    HardwareInfo {
        cpu,
        threads,
        gpu,
        gpu_gen,
        vram_gb,
        ram_gb,
        os_name,
        os_build,
        screen_width,
        screen_height,
        is_ultrawide,
        warning: warnings.join("; "),
    }
}

fn read_cpu_name() -> Option<String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm
        .open_subkey("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0")
        .ok()?;
    let name: String = key.get_value("ProcessorNameString").ok()?;
    Some(name.trim().to_string())
}

fn read_primary_amd_gpu() -> (String, u64) {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let class_path = "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let mut candidates: Vec<(String, u64, bool)> = Vec::new();

    if let Ok(class_key) = hklm.open_subkey(class_path) {
        for sub in class_key.enum_keys().flatten() {
            if !sub.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            if let Ok(adapter) = class_key.open_subkey(&sub) {
                let desc: String = match adapter.get_value("DriverDesc") {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                let vram = read_qw_memory_size(&adapter);
                let is_amd_discrete = (desc.contains("AMD") || desc.contains("Radeon"))
                    && !desc.ends_with("Graphics");
                candidates.push((desc, vram, is_amd_discrete));
            }
        }
    }

    // Prefer AMD discrete GPU with largest VRAM, else any GPU with largest VRAM
    if let Some(best) = candidates
        .iter()
        .filter(|(_, _, amd)| *amd)
        .max_by_key(|(_, vram, _)| *vram)
    {
        return (best.0.clone(), best.1);
    }

    if let Some(best) = candidates.iter().max_by_key(|(_, vram, _)| *vram) {
        return (best.0.clone(), best.1);
    }

    ("Unknown GPU".to_string(), 0)
}

fn read_qw_memory_size(key: &RegKey) -> u64 {
    if let Ok(v) = key.get_value::<u64, _>("HardwareInformation.qwMemorySize") {
        return v;
    }
    if let Ok(raw) = key.get_raw_value("HardwareInformation.qwMemorySize") {
        if raw.bytes.len() >= 8 {
            return u64::from_le_bytes(raw.bytes[..8].try_into().unwrap_or([0; 8]));
        } else if raw.bytes.len() >= 4 {
            return u32::from_le_bytes(raw.bytes[..4].try_into().unwrap_or([0; 4])) as u64;
        }
    }
    if let Ok(v) = key.get_value::<u32, _>("HardwareInformation.MemorySize") {
        return v as u64;
    }
    if let Ok(raw) = key.get_raw_value("HardwareInformation.MemorySize") {
        if raw.bytes.len() >= 4 {
            return u32::from_le_bytes(raw.bytes[..4].try_into().unwrap_or([0; 4])) as u64;
        }
    }
    0
}

fn detect_rdna_gen(name: &str) -> &'static str {
    let upper = name.to_uppercase();
    if let Some(pos) = upper.find("RX") {
        let rest = upper[pos + 2..].trim_start();
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.len() == 4 {
            if digits.starts_with('9') {
                return "RDNA4";
            } else if digits.starts_with('7') {
                return "RDNA3";
            } else if digits.starts_with('6') {
                return "RDNA2";
            }
        }
    }
    "Unknown"
}

fn read_windows_version() -> (String, String) {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok(cv) = hklm.open_subkey("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion") else {
        return ("Windows".to_string(), "".to_string());
    };
    let build: String = cv.get_value("CurrentBuildNumber").unwrap_or_default();
    let display_ver: String = cv.get_value("DisplayVersion").unwrap_or_default();
    let build_num: u32 = build.parse().unwrap_or(0);
    let major = if build_num >= 22000 { "Windows 11" } else { "Windows 10" };
    let name = if display_ver.is_empty() {
        major.to_string()
    } else {
        format!("{major} {display_ver}")
    };
    let build_label = if build.is_empty() {
        String::new()
    } else {
        format!("build {build}")
    };
    (name, build_label)
}

fn read_primary_screen_size() -> (u32, u32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    unsafe {
        let w = GetSystemMetrics(SM_CXSCREEN).max(1) as u32;
        let h = GetSystemMetrics(SM_CYSCREEN).max(1) as u32;
        (w, h)
    }
}

pub fn running_victory_pids() -> HashSet<u32> {
    let mut pids = HashSet::new();
    let Ok(mut sys) = System::new() else {
        return pids;
    };
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    for (pid, proc_) in sys.processes() {
        let name = proc_.name().to_string_lossy().to_ascii_lowercase();
        if name == "victory.exe" {
            pids.insert(pid.as_u32());
        }
    }
    pids
}

pub fn inspect_amd_hkids() -> HkidStatus {
    let live = running_victory_pids();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) = hkcu.open_subkey("Software\\AMD\\HKIDs") else {
        return HkidStatus {
            stale_count: 0,
            total_victory_count: 0,
            cleaned: 0,
            snipping_restarted: false,
        };
    };

    let mut total = 0usize;
    let mut stale = 0usize;
    for (name, _) in key.enum_values().flatten() {
        if let Some(pid) = parse_hkid_victory_pid(&name) {
            total += 1;
            if !live.contains(&pid) {
                stale += 1;
            }
        }
    }

    HkidStatus {
        stale_count: stale,
        total_victory_count: total,
        cleaned: 0,
        snipping_restarted: false,
    }
}

pub fn clean_stale_amd_hkids(restart_snipping: bool) -> HkidStatus {
    let live = running_victory_pids();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut cleaned = 0usize;
    let mut total = 0usize;

    if let Ok(key) = hkcu.open_subkey_with_flags("Software\\AMD\\HKIDs", KEY_READ | KEY_WRITE) {
        let names: Vec<String> = key
            .enum_values()
            .flatten()
            .map(|(n, _)| n)
            .collect();
        for name in names {
            if let Some(pid) = parse_hkid_victory_pid(&name) {
                total += 1;
                if !live.contains(&pid) && key.delete_value(&name).is_ok() {
                    cleaned += 1;
                }
            }
        }
    }

    let mut snipping_restarted = false;
    if restart_snipping {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(out) = Command::new("taskkill")
            .args(["/F", "/IM", "SnippingTool.exe"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            snipping_restarted = out.status.success();
        }
    }

    let after = inspect_amd_hkids();
    HkidStatus {
        stale_count: after.stale_count,
        total_victory_count: total.saturating_sub(cleaned),
        cleaned,
        snipping_restarted,
    }
}

fn parse_hkid_victory_pid(name: &str) -> Option<u32> {
    let lower = name.to_ascii_lowercase();
    let hex = lower.strip_suffix("*victory.exe")?;
    if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}
