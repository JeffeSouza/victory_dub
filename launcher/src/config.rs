use crate::hardware::HardwareInfo;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const GAME_EXE_NAME: &str = "game_scarlett_master.exe";
pub const TITLE_ID: &str = "7952987A";
pub const CUSTOM_EXE_DEFAULT: &str = r"C:\GTA\victory-amd-jeff\target\release\victory.exe";
pub const RUNTIME_ROOT_DEFAULT: &str = r"D:\Games\GTA\AMD";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LauncherSettings {
    pub game_dir: String,
    pub quality: String,
    pub resolution: String,
    pub console: String,
    pub frame_rate: String,
    pub ray_tracing: String,
    pub window: String,
    pub overlay: String,
    pub mouse: String,
    pub mouse_sens: String,
    pub prompts: String,
    pub shadows: String,
    pub lod_scale: String,
    pub small_cull: String,
    pub vehicle_lod_bias: String,
    pub near_mode: String,
    pub lighting: String,
    pub performance: String,
    pub upscaler: String,
    pub upscale_quality: String,
    pub fsr_sharp: String,
    pub frame_gen: String,
    pub precompile: String,
    pub skip_intro: String,
    pub ultrawide: String,
    pub binary: String,
    pub bvh_skip: String,
    pub section_256mb: String,
    pub anti_stutter: String,
    pub scoped_barriers: String,
    pub heap_recheck: String,
    pub gpu_profile: String,
    pub extra: String,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            game_dir: r"".to_string(),
            quality: "Low".to_string(),
            resolution: "1080p".to_string(),
            console: "Series S".to_string(),
            frame_rate: "Locked 30".to_string(),
            ray_tracing: "Off".to_string(),
            window: "Borderless".to_string(),
            overlay: "On".to_string(),
            mouse: "On".to_string(),
            mouse_sens: "3.0".to_string(),
            prompts: "PC Keys".to_string(),
            shadows: "1024px (faster)".to_string(),
            lod_scale: "Default".to_string(),
            small_cull: "2.0".to_string(),
            vehicle_lod_bias: "0.5".to_string(),
            near_mode: "Balanced".to_string(),
            lighting: "Balanced Bright".to_string(),
            performance: "Off".to_string(),
            upscaler: "FSR 3".to_string(),
            upscale_quality: "Balanced".to_string(),
            fsr_sharp: "0.5".to_string(),
            frame_gen: "Off".to_string(),
            precompile: "On".to_string(),
            skip_intro: "On".to_string(),
            ultrawide: "Off".to_string(),
            binary: "Custom Native".to_string(),
            bvh_skip: "On".to_string(),
            section_256mb: "On".to_string(),
            anti_stutter: "On".to_string(),
            scoped_barriers: "On".to_string(),
            heap_recheck: "Off".to_string(),
            gpu_profile: "On".to_string(),
            extra: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathsInfo {
    pub runtime_root: String,
    pub ini_path: String,
    pub custom_exe: String,
    pub custom_exe_exists: bool,
    pub stock_exe: String,
    pub stock_exe_exists: bool,
    pub active_exe: String,
    pub active_build_label: String,
    pub game_exe_found: bool,
    pub cache_size_mb: f64,
    pub cache_files: usize,
    pub save_exists: bool,
    pub version: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TierPlan {
    pub env: BTreeMap<String, String>,
    pub console: String,
    pub console_label: String,
    pub quality_resolved: String,
    pub resolution_resolved: String,
    pub upscaler_resolved: String,
    pub framegen_resolved: String,
    pub summary: String,
}

pub fn detect_runtime_root() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("victory.ini").exists() || dir.join("fidelityfx").exists() {
                return dir.to_path_buf();
            }
        }
    }
    let default_root = PathBuf::from(RUNTIME_ROOT_DEFAULT);
    if default_root.exists() {
        return default_root;
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn detect_custom_exe() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        // C:\GTA\victory-amd-jeff\launcher\target\release\victory-launcher.exe -> ..\..\..\target\release\victory.exe
        for ancestor in exe.ancestors().skip(1) {
            let candidate = ancestor.join("target").join("release").join("victory.exe");
            if candidate.exists() {
                return candidate;
            }
        }
    }
    PathBuf::from(CUSTOM_EXE_DEFAULT)
}

pub fn load_settings(root: &Path) -> LauncherSettings {
    let mut s = LauncherSettings::default();
    let ini_path = root.join("victory.ini");
    if let Ok(content) = fs::read_to_string(&ini_path) {
        let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                let k = k.trim();
                let v = v.trim().to_string();
                match k {
                    "GameDir" => s.game_dir = v,
                    "Quality" => s.quality = v,
                    "Resolution" => s.resolution = v,
                    "Console" => s.console = strip_paren_hint(&v),
                    "FrameRate" => s.frame_rate = v,
                    "RayTracing" => s.ray_tracing = v,
                    "Window" => s.window = v,
                    "Overlay" => s.overlay = v,
                    "Mouse" => s.mouse = v,
                    "MouseSens" => s.mouse_sens = v,
                    "Prompts" => s.prompts = v,
                    "Shadows" => s.shadows = v,
                    "LodScale" => s.lod_scale = v,
                    "SmallCull" => s.small_cull = v,
                    "VehicleLodBias" => s.vehicle_lod_bias = v,
                    "NearMode" => s.near_mode = v,
                    "Lighting" => s.lighting = v,
                    "Performance" => s.performance = v,
                    "Upscaler" => s.upscaler = strip_paren_hint(&v),
                    "UpscaleQuality" => s.upscale_quality = v,
                    "FsrSharp" => s.fsr_sharp = v,
                    "FrameGen" => s.frame_gen = strip_paren_hint(&v),
                    "Precompile" => s.precompile = v,
                    "SkipIntro" => s.skip_intro = v,
                    "Ultrawide" => s.ultrawide = v,
                    "Binary" => s.binary = v,
                    "BvhSkip" => s.bvh_skip = v,
                    "Section256MB" => s.section_256mb = v,
                    "AntiStutter" => s.anti_stutter = v,
                    "ScopedBarriers" => s.scoped_barriers = v,
                    "HeapRecheck" => s.heap_recheck = v,
                    "GpuProfile" => s.gpu_profile = v,
                    "Extra" => s.extra = v,
                    _ => {}
                }
            }
        }
    }

    if s.game_dir.is_empty() || !Path::new(&s.game_dir).join(GAME_EXE_NAME).exists() {
        let fallbacks = [
            PathBuf::from(r""),
            root.parent().unwrap_or(root).to_path_buf(),
            root.to_path_buf(),
        ];
        for cand in fallbacks {
            if cand.join(GAME_EXE_NAME).exists() {
                s.game_dir = cand.to_string_lossy().to_string();
                break;
            }
        }
    }
    s
}

pub fn save_settings(root: &Path, s: &LauncherSettings) -> Result<(), String> {
    let ini_path = root.join("victory.ini");
    let console_out = if s.console == "Series X" {
        "Series X (heavier)"
    } else {
        s.console.as_str()
    };
    let fg_out = if s.frame_gen == "Auto" {
        "Auto (newest for this card)"
    } else {
        s.frame_gen.as_str()
    };

    let lines = [
        format!("GameDir={}", s.game_dir.trim()),
        format!("Quality={}", s.quality),
        format!("Resolution={}", s.resolution),
        format!("Console={}", console_out),
        format!("FrameRate={}", s.frame_rate),
        format!("RayTracing={}", s.ray_tracing),
        format!("Window={}", s.window),
        format!("Overlay={}", s.overlay),
        format!("Mouse={}", s.mouse),
        format!("MouseSens={}", s.mouse_sens),
        format!("Prompts={}", s.prompts),
        format!("Shadows={}", s.shadows),
        format!("LodScale={}", s.lod_scale),
        format!("SmallCull={}", s.small_cull),
        format!("VehicleLodBias={}", s.vehicle_lod_bias),
        format!("NearMode={}", s.near_mode),
        format!("Lighting={}", s.lighting),
        format!("Performance={}", s.performance),
        format!("Upscaler={}", s.upscaler),
        format!("UpscaleQuality={}", s.upscale_quality),
        format!("FsrSharp={}", s.fsr_sharp),
        format!("FrameGen={}", fg_out),
        format!("Precompile={}", s.precompile),
        format!("SkipIntro={}", s.skip_intro),
        format!("Ultrawide={}", s.ultrawide),
        format!("Binary={}", s.binary),
        format!("BvhSkip={}", s.bvh_skip),
        format!("Section256MB={}", s.section_256mb),
        format!("AntiStutter={}", s.anti_stutter),
        format!("ScopedBarriers={}", s.scoped_barriers),
        format!("HeapRecheck={}", s.heap_recheck),
        format!("GpuProfile={}", s.gpu_profile),
        format!("Extra={}", s.extra.trim()),
    ];
    let body = lines.join("\r\n") + "\r\n";
    fs::write(&ini_path, body).map_err(|e| format!("Falha ao salvar victory.ini: {e}"))
}

pub fn recommended_rx6600_preset(current_game_dir: &str) -> LauncherSettings {
    LauncherSettings {
        game_dir: current_game_dir.to_string(),
        quality: "Low".to_string(),
        resolution: "1080p".to_string(),
        console: "Series S".to_string(),
        frame_rate: "Locked 30".to_string(),
        ray_tracing: "Off".to_string(),
        window: "Borderless".to_string(),
        overlay: "On".to_string(),
        mouse: "On".to_string(),
        mouse_sens: "3.0".to_string(),
        prompts: "PC Keys".to_string(),
        shadows: "1024px (faster)".to_string(),
        lod_scale: "Default".to_string(),
        small_cull: "2.0".to_string(),
        vehicle_lod_bias: "0.5".to_string(),
        near_mode: "Balanced".to_string(),
        lighting: "Balanced Bright".to_string(),
        performance: "Off".to_string(),
        upscaler: "FSR 3".to_string(),
        upscale_quality: "Balanced".to_string(),
        fsr_sharp: "0.5".to_string(),
        frame_gen: "Off".to_string(),
        precompile: "On".to_string(),
        skip_intro: "On".to_string(),
        ultrawide: "Off".to_string(),
        binary: "Custom Native".to_string(),
        bvh_skip: "On".to_string(),
        section_256mb: "On".to_string(),
        anti_stutter: "On".to_string(),
        scoped_barriers: "On".to_string(),
        heap_recheck: "Off".to_string(),
        gpu_profile: "On".to_string(),
        extra: String::new(),
    }
}

pub fn inspect_paths(root: &Path, s: &LauncherSettings) -> PathsInfo {
    let custom_exe = detect_custom_exe();
    let custom_exists = custom_exe.exists();
    let stock_exe = root.join("victory.exe");
    let stock_exists = stock_exe.exists();

    let use_custom = s.binary != "Stock" && custom_exists;
    let active_exe = if use_custom {
        custom_exe.clone()
    } else {
        stock_exe.clone()
    };

    let base_ver = fs::read_to_string(root.join("version.txt"))
        .map(|v| v.trim().to_string())
        .unwrap_or_else(|_| "v2026.11.30.8".to_string());
    let version = if use_custom {
        format!("{base_ver}+jeff")
    } else {
        base_ver
    };
    let active_build_label = if use_custom {
        "victory-amd-jeff (Native AVX2)".to_string()
    } else {
        "Stock VIctory AMD".to_string()
    };

    let game_exe_found = !s.game_dir.is_empty() && Path::new(&s.game_dir).join(GAME_EXE_NAME).exists();
    let (cache_files, cache_bytes) = dir_stats(&root.join("cache"));
    let save_exists = root.join("data").join(TITLE_ID).join("saves").exists();

    PathsInfo {
        runtime_root: root.to_string_lossy().to_string(),
        ini_path: root.join("victory.ini").to_string_lossy().to_string(),
        custom_exe: custom_exe.to_string_lossy().to_string(),
        custom_exe_exists: custom_exists,
        stock_exe: stock_exe.to_string_lossy().to_string(),
        stock_exe_exists: stock_exists,
        active_exe: active_exe.to_string_lossy().to_string(),
        active_build_label,
        game_exe_found,
        cache_size_mb: ((cache_bytes as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0,
        cache_files,
        save_exists,
        version,
    }
}

fn dir_stats(dir: &Path) -> (usize, u64) {
    let mut count = 0usize;
    let mut bytes = 0u64;
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let (c, b) = dir_stats(&p);
                count += c;
                bytes += b;
            } else if let Ok(meta) = entry.metadata() {
                count += 1;
                bytes += meta.len();
            }
        }
    }
    (count, bytes)
}

fn strip_paren_hint(val: &str) -> String {
    match val.find(" (") {
        Some(idx) => val[..idx].trim().to_string(),
        None => val.trim().to_string(),
    }
}

pub fn build_tier_plan(root: &Path, hw: &HardwareInfo, s: &LauncherSettings) -> TierPlan {
    let mut env = BTreeMap::<String, String>::new();

    // Base proven env (exact match with D:\Games\GTA\AMD\VIctory.ps1)
    let base: &[(&str, &str)] = &[
        ("VICTORY_FSR_PC", "1"),
        ("VICTORY_SCALAR_SPLITS", "0"),
        ("VICTORY_FRAMEGEN_AHEAD", "1"),
        ("VICTORY_FRAMEGEN_HUDLESS", "1"),
        ("VICTORY_COMPUTE_WAIT_MS", "5000"),
        ("VICTORY_COMPUTE_LATE_WAIT_MS", "400"),
        ("VICTORY_HELPER_PRIORITY", "1"),
        ("VICTORY_PROCESS_PRIORITY", "normal"),
        ("VICTORY_SUBMIT_FRAMES", "2"),
        ("VICTORY_SUBMIT_DEPTH", "128"),
        ("VICTORY_CARD_STEPS", "2"),
        ("VICTORY_PLACED_ORDER", "1"),
        ("VICTORY_FETCH_CHECK", "1"),
        ("VICTORY_TEXTURE_NO_WAIT", "1"),
        ("VICTORY_TEXTURE_LOOK_MS", "1000"),
        ("VICTORY_TEXTURE_STAGE_MS", "12"),
        ("VICTORY_TEXTURE_HASH_RARE", "1"),
        ("VICTORY_NULL_COPIED", "1"),
        ("VICTORY_RELAY", "2"),
        ("VICTORY_WIDE_BACK", "1"),
        ("VICTORY_WIDE_SPIN", "0"),
        ("VICTORY_RAW_MOVE_AMD", "1"),
        ("VICTORY_TEXBACK_ASYNC", "1"),
        ("VICTORY_LIST_VIEWS_FRAME", "1"),
        ("VICTORY_SHARE_TABLES", "0"),
        ("VICTORY_CARD_REHASH_RUNS", "1"),
        ("VICTORY_JOIN_COPIES", "1"),
        ("VICTORY_JOIN_BARRIERS", "1"),
        ("VICTORY_UP_QUEUE", "1"),
        ("VICTORY_INDIRECT_WINDOW", "0"),
        ("VICTORY_RELAY_COPY", "1"),
        ("VICTORY_INDIRECT_BATCH", "2"),
        ("VICTORY_MAP_THREADS", "1"),
        ("VICTORY_CARD_AWAKE", "1"),
        ("VICTORY_SHOW_AFTER", "1"),
        ("VICTORY_PIPELINE_WAIT_MS", "32"),
        ("VICTORY_KEEP_SHOWN", "2"),
        ("VICTORY_TEXTURE_AWAY_MS", "10000"),
        ("VICTORY_THIN", "1"),
        ("VICTORY_THIN_THREADS", "4"),
        ("VICTORY_LAND_THREADS", "3"),
        ("VICTORY_LAND_SKIP", "1"),
        ("VICTORY_JOIN_PARTS", "16"),
        ("VICTORY_UPLOAD_AHEAD", "1"),
        ("VICTORY_HOLES_ONCE", "30"),
        ("VICTORY_FILE_CACHE", "1"),
        ("VICTORY_WC_NO_BACK", "1"),
        ("VICTORY_WC_KEEP_STORES", "1"),
        ("VICTORY_CLOSED_PLAN", "1"),
        ("VICTORY_PORT_JOURNAL", "1"),
        ("VICTORY_PORT_GUARD", "1"),
        ("VICTORY_PORT_DESCRIPTORS", "1"),
        ("VICTORY_SWEEP_ASYNC", "1"),
        ("VICTORY_LIBRARY", "1"),
        ("VICTORY_LIBRARY_STORE_LATER", "1"),
        ("VICTORY_LIBRARY_SAVE_S", "60"),
        ("VICTORY_PIPELINE_BOOK", "1"),
        ("VICTORY_PIPELINE_WORKERS", "4"),
        ("VICTORY_RESIDENCY", "1"),
        ("VICTORY_SEGMENT_TIGHT", "92"),
        ("VICTORY_STAGING_IDLE_MS", "1500"),
        ("VICTORY_WINDOW_IDLE_MS", "2500"),
        ("VICTORY_SCRATCH_SPARE_MB", "128"),
        ("VICTORY_READ_KEEP_MB", "16"),
        ("VICTORY_WAIT_RESIDENT", "textures"),
        ("VICTORY_KEEP_FREED", "0"),
        ("VICTORY_LIST_IDLE_MOST", "1024"),
        ("VICTORY_LIST_IDLE_TRIM_S", "60"),
        ("VICTORY_LATE_WAIT_LISTS", "160"),
        ("VICTORY_BURY_LAG", "4"),
        ("VICTORY_SNAPSHOT_POOL", "32"),
        ("VICTORY_MEMORY_MAP", "0"),
        ("VICTORY_FILE_PHYSICAL", "auto"),
        ("VICTORY_STAGING_BAR", "0"),
        ("VICTORY_SEND_BAR", "0"),
        ("VICTORY_VIEW_HEAP_BITS", "22"),
        ("VICTORY_SKIP_PIPELINES", "240cb516c1af0bc3"),
        ("VICTORY_KBM_PC", "1"),
        ("VICTORY_PANEL", "1"),
        ("VICTORY_PORT_CONSTANTS", "1"),
        ("VICTORY_PORT_ALL", "1"),
        ("VICTORY_CARD_BUFFERS_MIN_MB", "1"),
        ("VICTORY_WINDOW_KB", "512"),
        ("VICTORY_WINDOW_TAILS", "1"),
        ("VICTORY_POOL_SMALL", "1"),
        ("VICTORY_WIDE_MERGE", "1"),
        ("VICTORY_PORT_CBV", "1"),
        ("VICTORY_PORT_CBV_SHADOW", "2"),
        ("VICTORY_FSR_4K", "performance"),
        ("VICTORY_FILL_TITLE", "2"),
        ("MIMALLOC_PURGE_DELAY", "0"),
        ("MIMALLOC_ARENA_EAGER_COMMIT", "0"),
        ("VICTORY_WINDOWS_BAR_MB", "1024"),
        ("VICTORY_CARD_WINDOWS_MB", "2560"),
    ];
    for (k, v) in base {
        env.insert((*k).to_string(), (*v).to_string());
    }

    // Lighting preset
    if s.lighting == "Stock" {
        env.insert("VICTORY_AMBIENT".into(), "1.0".into());
    } else if s.lighting == "Bright Night" {
        env.insert("VICTORY_AMBIENT".into(), "1.6".into());
        env.insert("VICTORY_AMBIENT_AIR".into(), "0.85".into());
        env.insert("VICTORY_AMBIENT_REFLECT".into(), "1.0".into());
        env.insert("VICTORY_AMBIENT_SHADE".into(), "0.95,0.75".into());
    } else {
        env.insert("VICTORY_AMBIENT".into(), "1.25".into());
        env.insert("VICTORY_AMBIENT_AIR".into(), "0.6".into());
        env.insert("VICTORY_AMBIENT_REFLECT".into(), "1.0".into());
        env.insert("VICTORY_AMBIENT_SHADE".into(), "0.7,0.5".into());
    }

    // Paths & logging
    env.insert("VICTORY_GAME_DIR".into(), s.game_dir.clone());
    env.insert("VICTORY_CACHE_DIR".into(), root.join("cache").to_string_lossy().to_string());
    env.insert("VICTORY_DATA_DIR".into(), root.join("data").to_string_lossy().to_string());
    env.insert("VICTORY_FIDELITYFX_DIR".into(), root.join("fidelityfx").to_string_lossy().to_string());
    env.insert("VICTORY_LOG".into(), "info".into());

    // Quality tier
    let quality = if s.quality == "Auto" {
        if hw.vram_gb >= 16 {
            "High"
        } else if hw.vram_gb >= 12 {
            "Medium"
        } else {
            "Low"
        }
    } else {
        s.quality.as_str()
    };

    match quality {
        "High" => {
            env.insert("VICTORY_TEXTURE_MAX".into(), "1024".into());
            env.insert("VICTORY_CARD_BUFFERS_MB".into(), "1024".into());
            if hw.vram_gb <= 10 {
                // Wave 13 (8 GB RX 6600): promote hot geometry/compute buffers &
                // read-only vertex/index windows into 224 GB/s VRAM up to 80% of
                // DXGI budget (eliminating PCIe x8 saturation on 9.8k city draws)
                // while keeping >=1.4 GB guaranteed room for `pool_tex`.
                env.insert("VICTORY_TEXTURE_KEEP_PERCENT".into(), "72".into());
                env.insert("VICTORY_TEXTURE_ROOM_PERCENT".into(), "88".into());
                env.insert("VICTORY_CARD_ROOM_FOR_TARGETS_MB".into(), "1024".into());
                env.insert("VICTORY_WINDOWS_BAR_MB".into(), "768".into());
                env.insert("VICTORY_WINDOWS_BAR_PERCENT".into(), "80".into());
                env.insert("VICTORY_CARD_WINDOWS_MB".into(), "768".into());
                env.insert("VICTORY_CARD_WINDOWS_PERCENT".into(), "80".into());
            }
        }
        "Medium" => {
            env.insert("VICTORY_TEXTURE_MAX".into(), "1024".into());
            env.insert("VICTORY_TEXTURE_ROOM_PERCENT".into(), if hw.vram_gb <= 10 { "88" } else { "90" }.into());
            env.insert("VICTORY_TEXTURE_KEEP_PERCENT".into(), if hw.vram_gb <= 10 { "72" } else { "80" }.into());
            env.insert("VICTORY_CARD_BUFFERS_MB".into(), "1024".into());
            env.insert("VICTORY_CARD_WINDOWS_MB".into(), "768".into());
            env.insert("VICTORY_CARD_WINDOWS_PERCENT".into(), if hw.vram_gb <= 10 { "80" } else { "75" }.into());
            env.insert("VICTORY_CARD_ROOM_FOR_TARGETS_MB".into(), if hw.vram_gb <= 10 { "1024" } else { "1280" }.into());
            if hw.vram_gb <= 10 {
                env.insert("VICTORY_WINDOWS_BAR_MB".into(), "768".into());
                env.insert("VICTORY_WINDOWS_BAR_PERCENT".into(), "80".into());
            }
        }
        _ => {
            // Wave 13 tuned 8 GB Low tier: move hot shader/geometry buffers &
            // vertex/index windows off PCIe x8 shared RAM into VRAM up to 80%
            // DXGI budget (gracefully falls back if ReBAR/GPU_UPLOAD is off),
            // while Wave 12's contiguous-fit `pool_tex` guard prevents VRAM overflow.
            env.insert("VICTORY_TEXTURE_MAX".into(), "1024".into());
            env.insert("VICTORY_TEXTURE_KEEP_PERCENT".into(), "72".into());
            env.insert("VICTORY_TEXTURE_ROOM_PERCENT".into(), "88".into());
            env.insert("VICTORY_TEXTURE_STAGE_MB".into(), "64".into());
            env.insert("VICTORY_CARD_BUFFERS_MIN_KB".into(), "128".into());
            env.insert("VICTORY_CARD_BUFFERS_MB".into(), "1024".into());
            env.insert("VICTORY_CARD_ROOM_FOR_TARGETS_MB".into(), "1024".into());
            env.insert("VICTORY_SEGMENT_TIGHT".into(), "80".into());
            env.insert("VICTORY_WINDOWS_BAR_MB".into(), "768".into());
            env.insert("VICTORY_WINDOWS_BAR_PERCENT".into(), "80".into());
            env.insert("VICTORY_CARD_WINDOWS_MB".into(), "768".into());
            env.insert("VICTORY_CARD_WINDOWS_PERCENT".into(), "80".into());
        }
    }

    // RAM tuning
    if hw.ram_gb < 24 {
        env.insert("VICTORY_FILE_PHYSICAL".into(), "1".into());
        env.insert("VICTORY_WINDOW_IDLE_MS".into(), "2000".into());
        env.insert("VICTORY_WINDOW_BUDGET_MB".into(), "96".into());
    } else {
        env.insert("VICTORY_FILE_PHYSICAL".into(), "0".into());
        // On 24-32+ GB hosts, Windows standby cache + locked working set can
        // push `ullAvailPhys` below 3 GiB even with 15+ GiB free commit; use
        // the 1.5/2.5 GiB physical-only line so sweep doesn't falsely wipe pools.
        env.insert("VICTORY_PRESSURE_PHYSICAL".into(), "1".into());
        env.insert("VICTORY_WINDOW_IDLE_MS".into(), "6000".into());
        env.insert("VICTORY_WINDOW_BUDGET_MB".into(), "512".into());
    }

    env.insert("VICTORY_LIST_IDLE_MOST".into(), if hw.ram_gb >= 24 { "512" } else { "384" }.into());
    env.insert("VICTORY_LIST_IDLE_TRIM_S".into(), "30".into());
    env.insert("VICTORY_LATE_WAIT_LISTS".into(), "384".into());
    env.insert("VICTORY_SNAPSHOT_POOL".into(), "24".into());
    env.insert("VICTORY_STAGING_MAX_MB".into(), "96".into());
    env.insert("VICTORY_STAGING_IDLE_MS".into(), "1000".into());
    env.insert("VICTORY_CARD_WINDOW_IDLE_MS".into(), "30000".into());
    env.insert("VICTORY_READ_KEEP_MB".into(), "8".into());
    env.insert("VICTORY_SEND_SPARE_MB".into(), if hw.ram_gb >= 24 { "512" } else { "128" }.into());
    env.insert("VICTORY_SCRATCH_SPARE_MB".into(), "128".into());
    // Wave 7: indexed texture due cursor (O(due) instead of O(10,000+) scan) +
    // wave-uniform structured 16-byte vector loads for by-address memory walks.
    env.insert("VICTORY_TEXTURE_DUE_CURSOR".into(), "1".into());
    env.insert("VICTORY_MEMORY_PEEL".into(), "2".into());
    env.insert("VICTORY_MEMORY_UINT4".into(), "1".into());
    // Wave 8: RDNA2 GPU shader throughput (vectorized 4-dword raw loads +
    // plain fmul for legacy_mul to lower VGPR pressure) + hybrid P-core CPU
    // scheduling (`VICTORY_TITLE_AFFINITY=ignore`, PR #3635).
    env.insert("VICTORY_SHADER_OPT".into(), "127".into());
    env.insert("VICTORY_LEGACY_MUL_PLAIN".into(), "1".into());
    env.insert("VICTORY_TITLE_AFFINITY".into(), "ignore".into());
    // Note: keep `VICTORY_EARLY_ALL` unset! `host-pipelines.bin` (from `warm --library`)
    // already loads pipelines on-demand with zero compile stutter (`made=0`), whereas
    // `VICTORY_EARLY_ALL=1` forces all ~84k D3D12 PSOs into driver memory at startup
    // (+1.6 GB VRAM / +7 GB RAM on 8 GB GPUs, starving `pool_tex` and thrashing VRAM).

    // CPU threads
    let t = hw.threads;
    env.insert("VICTORY_LANE_CORE".into(), "1".into());
    if t > 16 {
        let workers = (t / 4).min(6);
        env.insert("VICTORY_PIPELINE_WORKERS".into(), workers.to_string());
        env.insert("VICTORY_THIN_THREADS".into(), "6".into());
        env.insert("VICTORY_LAND_THREADS".into(), "3".into());
    } else {
        env.insert("VICTORY_PIPELINE_WORKERS".into(), "2".into());
        env.insert("VICTORY_THIN_THREADS".into(), if t >= 16 { "6" } else { "4" }.into());
        env.insert("VICTORY_LAND_THREADS".into(), if t >= 16 { "3" } else { "2" }.into());
        if t < 12 {
            env.insert("VICTORY_JOIN_PARTS".into(), "12".into());
        }
    }
    if t <= 12 {
        env.insert("VICTORY_HELPER_PRIORITY".into(), "0".into());
        env.insert("VICTORY_SUBMIT_FRAMES".into(), "1".into());
    }

    // Console profile
    let cp_clean = strip_paren_hint(&s.console);
    let console_label = if cp_clean == "Series X" { "Series X" } else { "Series S" };
    let console = if console_label == "Series X" { "series-x" } else { "series-s" };
    if console == "series-s" {
        env.insert("VICTORY_FSR_4K".into(), "0".into());
    }

    // Resolution & Ultrawide
    let natural = if console == "series-x" { "4K" } else { "1080p" };
    let uw_dll = root.join("ultrawide").join("vi-ultrawide.dll");
    let custom_size = if s.ultrawide != "Off" && hw.is_ultrawide && uw_dll.exists() {
        Some(format!("{}x{}", hw.screen_width, hw.screen_height))
    } else if matches!(s.resolution.as_str(), "1080p" | "1440p" | "4K")
        && s.resolution != natural
        && uw_dll.exists()
    {
        Some(match s.resolution.as_str() {
            "4K" => "3840x2160".to_string(),
            "1440p" => "2560x1440".to_string(),
            _ => "1920x1080".to_string(),
        })
    } else {
        None
    };

    let (res_label, is_custom) = if let Some(sz) = custom_size {
        env.insert("VICTORY_DISPLAY_MODE".into(), sz.clone());
        env.insert("VICTORY_ULTRAWIDE_DLL".into(), uw_dll.to_string_lossy().to_string());
        env.insert("VICTORY_FSR_4K".into(), "0".into());
        (sz, true)
    } else {
        let dm = if s.resolution == "Auto" {
            if hw.vram_gb >= 16 { "1440p" } else { "1080p" }
        } else {
            s.resolution.as_str()
        };
        let mode_str = match dm {
            "4K" => "3840x2160",
            "1440p" => "2560x1440",
            "936p" => "1664x936",
            "720p" => "1280x720",
            _ => "1920x1080",
        };
        env.insert("VICTORY_DISPLAY_MODE".into(), mode_str.into());
        if matches!(dm, "720p" | "936p") {
            env.insert("VICTORY_OUTPUT".into(), mode_str.into());
            (dm.to_string(), false)
        } else {
            (natural.to_string(), false)
        }
    };

    // Upscaler
    let mut up = strip_paren_hint(&s.upscaler);
    if up == "Auto" {
        up = if matches!(hw.gpu_gen.as_str(), "RDNA4" | "RDNA3") {
            "FSR 4".into()
        } else {
            "FSR 3".into()
        };
    }
    if up == "FSR 4" && !matches!(hw.gpu_gen.as_str(), "RDNA4" | "RDNA3" | "RDNA2") {
        up = "FSR 3".into();
    }
    let scale_val = match s.upscale_quality.as_str() {
        "Performance" => Some("0.5"),
        "Balanced" => Some("0.588"),
        _ => None,
    };
    if up == "Off" {
        env.insert("VICTORY_FSR_4K".into(), "0".into());
        env.insert("VICTORY_FSR_PC".into(), "0".into());
        if let Some(sv) = scale_val {
            env.insert("VICTORY_RENDER_SCALE".into(), sv.into());
        }
    } else {
        if up == "FSR 3" {
            env.insert("VICTORY_FSR_VERSION".into(), "3".into());
        }
        if let Ok(sh) = s.fsr_sharp.trim().parse::<f32>() {
            if sh.is_finite() && sh > 0.0 {
                env.insert("VICTORY_FSR_SHARP".into(), s.fsr_sharp.trim().to_string());
            }
        }
        if env.get("VICTORY_FSR_4K").map(|v| v.as_str()) != Some("0") {
            env.insert("VICTORY_FSR_4K".into(), s.upscale_quality.to_lowercase());
        } else if console == "series-s" && !is_custom {
            if let Some(sv) = scale_val {
                env.insert("VICTORY_FFX_SCALE".into(), sv.into());
                env.insert("VICTORY_RENDER_SCALE".into(), sv.into());
            }
        }
    }

    // Frame Generation
    let mut fg = strip_paren_hint(&s.frame_gen);
    if fg == "Auto" {
        fg = if matches!(hw.gpu_gen.as_str(), "RDNA4" | "RDNA3") {
            "FSR 4 FG".into()
        } else {
            "FSR 3 FG".into()
        };
    }
    if fg == "FSR 4 FG" && !matches!(hw.gpu_gen.as_str(), "RDNA4" | "RDNA3" | "RDNA2") {
        fg = "FSR 3 FG".into();
    }
    if up == "Off" || is_custom {
        fg = "Off".into();
    }

    // Frame pacing
    match s.frame_rate.as_str() {
        "Uncapped (unstable)" | "Uncapped" => {
            env.insert("VICTORY_FRAME_INTERVAL_MS".into(), "16.667".into());
        }
        _ => {
            env.insert("VICTORY_FRAME_INTERVAL_MS".into(), "33.333".into());
        }
    }
    env.insert("VICTORY_VSYNC".into(), "0".into());
    env.insert("VICTORY_ALLOW_TEARING".into(), "1".into());
    env.insert(
        "VICTORY_FIDELITYFX_FRAMEGEN".into(),
        match fg.as_str() {
            "FSR 3 FG" => "1",
            "FSR 4 FG" => "4",
            _ => "0",
        }
        .into(),
    );

    if s.ray_tracing == "Software" {
        env.insert("VICTORY_BVH_BUILDER".into(), "1".into());
    } else if s.bvh_skip != "Off" {
        env.insert("VICTORY_BVH_SKIP".into(), "1".into());
    }
    if s.section_256mb != "Off" {
        env.insert("VICTORY_SECTION_MB".into(), "256".into());
    }
    if s.anti_stutter != "Off" {
        env.insert("VICTORY_DSTORAGE_PRIORITY".into(), "-1".into());
        if hw.ram_gb >= 24 {
            env.insert("VICTORY_KEEP_RAM_GB".into(), "12".into());
        }
    }
    if s.gpu_profile == "On" {
        env.insert("VICTORY_CARD_SPANS".into(), "1".into());
    }
    env.insert(
        "VICTORY_SCOPED_BARRIERS".into(),
        if s.scoped_barriers == "Off" { "0" } else { "1" }.into(),
    );
    if s.heap_recheck == "Off" {
        env.insert("VICTORY_HEAP_RECHECK".into(), "0".into());
    }
    env.insert(
        "VICTORY_WINDOW_MODE".into(),
        if s.window == "Borderless" { "borderless" } else { "windowed" }.into(),
    );
    if s.mouse == "Off" {
        env.insert("VICTORY_KBM_PC".into(), "0".into());
    } else if let Ok(ms) = s.mouse_sens.trim().parse::<f32>() {
        if ms.is_finite() && ms > 0.0 {
            env.insert("VICTORY_MOUSE_SENS".into(), s.mouse_sens.trim().to_string());
        }
    }
    if s.overlay == "Off" {
        env.insert("VICTORY_PANEL".into(), "0".into());
    }
    if s.skip_intro == "On" {
        env.insert("VICTORY_SKIP_INTRO".into(), "1".into());
    }
    if s.prompts == "PC Keys" {
        env.insert("VICTORY_PROMPTS".into(), "keys".into());
    }

    // Engine switches (PR #3817)
    if let Some(sh) = match_prefix_value(&s.shadows, &["1024", "1280", "1536", "2048"]) {
        env.insert("VICTORY_LOW_SHADOWS".into(), sh.into());
    }
    if let Some(lod) = match_prefix_value(&s.lod_scale, &["0.75", "0.5", "0.35"]) {
        env.insert("VICTORY_LOD_SCALE".into(), lod.into());
    }
    if let Some(sc) = match_prefix_value(&s.small_cull, &["1.5", "2.0", "3.0"]) {
        env.insert("VICTORY_SMALL_CULL".into(), sc.into());
    }
    if let Some(vl) = match_prefix_value(&s.vehicle_lod_bias, &["0.5", "1.0"]) {
        env.insert("VICTORY_VEHICLE_LOD_BIAS".into(), vl.into());
    }

    // Selective Near Culling & Shadow Budget (Dark3581/VIctory-Near, byte-verified build 1.0.2.1)
    match s.near_mode.as_str() {
        "Smart" => {
            env.insert("VICTORY_NEAR_LAMPS".into(), "4".into());
            env.insert("VICTORY_NEAR_SUN".into(), "100".into());
            env.insert("VICTORY_NEAR_BEHIND".into(), "1".into());
            env.insert("VICTORY_NEAR_FAST".into(), "1".into());
            env.insert("VICTORY_NEAR_AHEAD".into(), "1".into());
        }
        "Balanced" => {
            // Keep shadow & behind-camera culling wins without hard-clipping
            // the aerial city (CAP=300), ocean (WATER=500), or breaking prop
            // LOD hierarchies (floating fences/leaves from FAR=0.05/DIST=0.8).
            env.insert("VICTORY_NEAR_LAMPS".into(), "4".into());
            env.insert("VICTORY_NEAR_SUN".into(), "100".into());
            env.insert("VICTORY_NEAR_BEHIND".into(), "1".into());
            env.insert("VICTORY_NEAR_FAST".into(), "1".into());
            env.insert("VICTORY_NEAR_AHEAD".into(), "1".into());
            env.insert("VICTORY_NEAR_FAR".into(), "0.5".into());
            env.remove("VICTORY_LOD_SCALE");
        }
        "Aggressive" => {
            env.insert("VICTORY_NEAR_LAMPS".into(), "4".into());
            env.insert("VICTORY_NEAR_SUN".into(), "100".into());
            env.insert("VICTORY_NEAR_BEHIND".into(), "1".into());
            env.insert("VICTORY_NEAR_FAST".into(), "1".into());
            env.insert("VICTORY_NEAR_AHEAD".into(), "1".into());
            env.insert("VICTORY_NEAR_CAP".into(), "150".into());
            env.insert("VICTORY_NEAR_WATER".into(), "300".into());
            env.insert("VICTORY_NEAR_ROADS".into(), "0.6".into());
            env.insert("VICTORY_NEAR_DISTANCE".into(), "0.4".into());
            env.insert("VICTORY_NEAR_FAR".into(), "0.02".into());
            env.remove("VICTORY_LOD_SCALE");
        }
        _ => {}
    }

    // Performance mode
    if s.performance == "On" {
        env.insert("VICTORY_TEXTURE_MAX".into(), "512".into());
        env.insert("VICTORY_FSR_4K".into(), "0".into());
        env.insert("VICTORY_STAGING_MAX_MB".into(), "96".into());
        env.insert("VICTORY_READ_KEEP_MB".into(), "8".into());
        env.insert("VICTORY_WINDOWS_BAR_MB".into(), "0".into());
        env.insert("VICTORY_CARD_WINDOWS_MB".into(), "0".into());
        if quality == "Low" {
            env.insert("VICTORY_TEXTURE_ROOM_PERCENT".into(), "56".into());
            env.insert("VICTORY_TEXTURE_KEEP_PERCENT".into(), "45".into());
            env.insert("VICTORY_CARD_BUFFERS_MB".into(), "512".into());
            env.insert("VICTORY_SEGMENT_TIGHT".into(), "78".into());
        }
        if console == "series-x" && up != "Off" {
            fg = "Off".into();
            env.insert("VICTORY_FIDELITYFX_FRAMEGEN".into(), "0".into());
        }
    }

    // Extra switches (KEY=VAL; KEY2=VAL2)
    for part in s.extra.split(';') {
        let p = part.trim();
        if let Some((k, v)) = p.split_once('=') {
            let key = k.trim();
            if (key.starts_with("VICTORY_") || key.starts_with("MIMALLOC_"))
                && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                env.insert(key.to_string(), v.trim().to_string());
            }
        }
    }

    let upscaler_resolved = if is_custom {
        "Game Upscaler".to_string()
    } else if up == "Off" {
        "Off".to_string()
    } else {
        format!("{up} {}", s.upscale_quality)
    };

    let mut parts = vec![
        format!("{quality} ({}px)", env.get("VICTORY_TEXTURE_MAX").map(|s| s.as_str()).unwrap_or("1024")),
        format!("{res_label} {console_label}"),
        upscaler_resolved.clone(),
    ];
    if fg != "Off" {
        parts.push(fg.clone());
    }
    if s.near_mode != "Off" {
        parts.push(format!("Near {}", s.near_mode));
    }
    if s.prompts == "PC Keys" {
        parts.push("PC Keys".to_string());
    }

    TierPlan {
        env,
        console: console.to_string(),
        console_label: console_label.to_string(),
        quality_resolved: quality.to_string(),
        resolution_resolved: res_label,
        upscaler_resolved,
        framegen_resolved: fg,
        summary: parts.join(" · "),
    }
}

fn match_prefix_value<'a>(input: &str, allowed: &[&'a str]) -> Option<&'a str> {
    let trimmed = input.trim();
    for val in allowed {
        if trimmed.starts_with(val) {
            return Some(val);
        }
    }
    None
}
