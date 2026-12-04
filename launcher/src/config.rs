//! The launcher's settings (`victory.ini`), the switch catalog and the plan
//! of environment variables handed to `victory.exe`.
//!
//! The switches the user turns on and off live in `catalog/switches.json`:
//! each says what it does, what was measured and which variables it sets.
//! The base variables every launch sets are there too, grouped. This file
//! only holds what depends on the hardware or on the graphics settings.

use crate::hardware::HardwareInfo;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const GAME_EXE_NAME: &str = "game_scarlett_master.exe";
pub const TITLE_ID: &str = "7952987A";

const CATALOG_JSON: &str = include_str!("../catalog/switches.json");

// ---------------------------------------------------------------- catalog

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct FlagText {
    pub name: String,
    pub does: String,
    pub measured: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Flag {
    pub id: String,
    pub category: String,
    /// `rec`, `base`, `exp`, `flat`, `risk` or `diag`.
    pub status: String,
    pub default: bool,
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub impacts: Vec<String>,
    #[serde(default)]
    pub source: Option<String>,
    pub pt: FlagText,
    pub en: FlagText,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaseGroup {
    pub id: String,
    pub pt: FlagText,
    pub en: FlagText,
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Catalog {
    pub version: u32,
    pub categories: Vec<String>,
    pub flags: Vec<Flag>,
    pub base: Vec<BaseGroup>,
}

impl Catalog {
    pub fn flag(&self, id: &str) -> Option<&Flag> {
        self.flags.iter().find(|f| f.id == id)
    }

    fn base_env(&self) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        for group in &self.base {
            env.extend(group.env.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
        env
    }

    pub fn defaults(&self) -> BTreeMap<String, bool> {
        self.flags.iter().map(|f| (f.id.clone(), f.default)).collect()
    }
}

pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(CATALOG_JSON).expect("catalog/switches.json is valid")
    })
}

// --------------------------------------------------------------- settings

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LauncherSettings {
    /// `auto`, `pt` or `en`.
    pub language: String,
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
    pub binary: String,
    /// `PC Keys` or `Xbox`: key caps over the title's button pictures.
    pub prompts: String,
    pub skip_intro: String,
    pub ultrawide: String,
    /// `On`: look for a newer release on GitHub when the launcher opens.
    pub update_check: String,
    /// Catalog switch id -> on.
    pub switches: BTreeMap<String, bool>,
    /// Free `KEY=VALUE;...` pairs, applied last.
    pub extra: String,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            language: "auto".into(),
            game_dir: String::new(),
            quality: "Low".into(),
            resolution: "1080p".into(),
            console: "Series S".into(),
            frame_rate: "Locked 30".into(),
            ray_tracing: "Off".into(),
            window: "Borderless".into(),
            overlay: "On".into(),
            mouse: "On".into(),
            mouse_sens: "3.0".into(),
            shadows: "1024px (faster)".into(),
            lod_scale: "Default".into(),
            small_cull: "2.0".into(),
            vehicle_lod_bias: "0.5".into(),
            near_mode: "Balanced".into(),
            lighting: "Balanced Bright".into(),
            performance: "Off".into(),
            upscaler: "FSR 3".into(),
            upscale_quality: "Balanced".into(),
            fsr_sharp: "0.5".into(),
            frame_gen: "Off".into(),
            precompile: "On".into(),
            binary: "Custom Native".into(),
            prompts: "PC Keys".into(),
            skip_intro: "On".into(),
            ultrawide: "Off".into(),
            update_check: "On".into(),
            switches: catalog().defaults(),
            extra: String::new(),
        }
    }
}

impl LauncherSettings {
    pub fn is_on(&self, id: &str) -> bool {
        self.switches
            .get(id)
            .copied()
            .unwrap_or_else(|| catalog().flag(id).is_some_and(|f| f.default))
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
            if dir.join("victory.ini").exists()
                || dir.join("fidelityfx").exists()
                || dir.join("victory.exe").exists()
            {
                return dir.to_path_buf();
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// The `victory.exe` beside the launcher, else the nearest
/// `target\release\victory.exe` above it (a launcher run from the checkout).
pub fn detect_custom_exe() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let local = dir.join("victory.exe");
            if local.exists() {
                return local;
            }
        }
        for ancestor in exe.ancestors().skip(1) {
            let candidate = ancestor.join("target").join("release").join("victory.exe");
            if candidate.exists() {
                return candidate;
            }
        }
    }
    PathBuf::from("victory.exe")
}

/// The ini keys the old launchers wrote for switches now in the catalog.
const LEGACY_KEYS: &[(&str, &str, bool)] = &[
    // (ini key, catalog id, value that means "on")
    ("BvhSkip", "bvh_skip", true),
    ("Section256MB", "section_256mb", true),
    ("AntiStutter", "anti_stutter", true),
    ("ScopedBarriers", "scoped_barriers", true),
    ("HeapRecheck", "skip_heap_recheck", false),
    ("GpuProfile", "card_spans", true),
];

pub fn load_settings(root: &Path) -> LauncherSettings {
    let content = fs::read_to_string(root.join("victory.ini")).unwrap_or_default();
    let mut s = parse_ini(&content);

    if s.game_dir.is_empty() || !Path::new(&s.game_dir).join(GAME_EXE_NAME).exists() {
        let fallbacks = [root.to_path_buf(), root.parent().unwrap_or(root).to_path_buf()];
        s.game_dir = fallbacks
            .iter()
            .find(|c| c.join(GAME_EXE_NAME).exists())
            .map(|c| c.to_string_lossy().to_string())
            .unwrap_or_default();
    }
    s
}

fn parse_ini(content: &str) -> LauncherSettings {
    let mut s = LauncherSettings::default();
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut listed: Option<Vec<String>> = None;
    let mut legacy = BTreeMap::<&str, bool>::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim().to_string());
        match k {
            "Language" => s.language = v,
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
            "Binary" => s.binary = v,
            "Prompts" => s.prompts = v,
            "SkipIntro" => s.skip_intro = v,
            "Ultrawide" => s.ultrawide = v,
            "UpdateCheck" => s.update_check = v,
            "Switches" => {
                listed = Some(
                    v.split(',')
                        .map(|p| p.trim().to_string())
                        .filter(|p| !p.is_empty())
                        .collect(),
                )
            }
            "Extra" => s.extra = v,
            other => {
                if let Some((_, id, on_means)) = LEGACY_KEYS.iter().find(|(key, _, _)| *key == other) {
                    legacy.insert(id, (v != "Off") == *on_means);
                }
            }
        }
    }

    let cat = catalog();
    match listed {
        // `Switches=` is the full list of what is on.
        Some(ids) => {
            for flag in &cat.flags {
                s.switches.insert(flag.id.clone(), ids.contains(&flag.id));
            }
        }
        // An ini from before the catalog: the old keys say the rest.
        None => {
            for (id, on) in legacy {
                s.switches.insert(id.to_string(), on);
            }
        }
    }
    s.extra = migrate_extra(&mut s.switches, &s.extra);
    s
}

/// Moves out of `extra` every catalog switch it holds whole (each of its
/// variables either in `extra` with the switch's value, or already in the
/// base with it): the switch is turned on and its pairs leave `extra`.
fn migrate_extra(switches: &mut BTreeMap<String, bool>, extra: &str) -> String {
    let cat = catalog();
    let base = cat.base_env();
    let mut pairs: Vec<(String, String)> = extra
        .split(';')
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .filter(|(k, _)| !k.is_empty())
        .collect();

    for flag in &cat.flags {
        let in_extra = |k: &String, v: &String| pairs.iter().any(|(pk, pv)| pk == k && pv == v);
        let whole = flag
            .env
            .iter()
            .all(|(k, v)| in_extra(k, v) || base.get(k) == Some(v));
        let any = flag.env.iter().any(|(k, v)| in_extra(k, v));
        if whole && any {
            switches.insert(flag.id.clone(), true);
            pairs.retain(|(k, v)| flag.env.get(k) != Some(v));
        }
    }
    pairs
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(";")
}

pub fn save_settings(root: &Path, s: &LauncherSettings) -> Result<(), String> {
    fs::write(root.join("victory.ini"), render_ini(s))
        .map_err(|e| format!("victory.ini: {e}"))
}

fn render_ini(s: &LauncherSettings) -> String {
    let console_out = if s.console == "Series X" { "Series X (heavier)" } else { s.console.as_str() };
    let fg_out = if s.frame_gen == "Auto" { "Auto (newest for this card)" } else { s.frame_gen.as_str() };
    let on: Vec<&str> = catalog()
        .flags
        .iter()
        .filter(|f| s.is_on(&f.id))
        .map(|f| f.id.as_str())
        .collect();

    let lines = [
        format!("Language={}", s.language),
        format!("GameDir={}", s.game_dir.trim()),
        format!("Quality={}", s.quality),
        format!("Resolution={}", s.resolution),
        format!("Console={console_out}"),
        format!("FrameRate={}", s.frame_rate),
        format!("RayTracing={}", s.ray_tracing),
        format!("Window={}", s.window),
        format!("Overlay={}", s.overlay),
        format!("Mouse={}", s.mouse),
        format!("MouseSens={}", s.mouse_sens),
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
        format!("FrameGen={fg_out}"),
        format!("Precompile={}", s.precompile),
        format!("Binary={}", s.binary),
        format!("Prompts={}", s.prompts),
        format!("SkipIntro={}", s.skip_intro),
        format!("Ultrawide={}", s.ultrawide),
        format!("UpdateCheck={}", s.update_check),
        format!("Switches={}", on.join(",")),
        format!("Extra={}", s.extra.trim()),
    ];
    lines.join("\r\n") + "\r\n"
}

/// Which card class the recommended profile was picked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CardTier {
    /// Up to 10 GB (or VRAM unknown): the profile measured on the RX 6600.
    Small,
    /// 11–15 GB: estimated, not measured.
    Medium,
    /// 16 GB and up: estimated, not measured.
    Large,
}

impl CardTier {
    pub fn of(hw: &HardwareInfo) -> Self {
        match hw.vram_gb {
            0..=10 => Self::Small,
            11..=15 => Self::Medium,
            _ => Self::Large,
        }
    }
    /// Only the small-card profile comes from measurements.
    pub fn measured(self) -> bool {
        self == Self::Small
    }
}

/// The recommended profile for this PC, keeping the game folder, the
/// language and Extra. Cards up to 10 GB get the profile measured on the
/// RX 6600; larger ones let VRAM pick texture quality and resolution
/// ("Auto"), with sharper shadows and lighter near culling: an estimate.
/// The upscaler follows the card's generation (FSR 4 on RDNA3/4). RAM and
/// core counts are handled when the plan is built.
pub fn recommended_preset(current: &LauncherSettings, hw: &HardwareInfo) -> LauncherSettings {
    let mut s = LauncherSettings {
        game_dir: current.game_dir.clone(),
        language: current.language.clone(),
        update_check: current.update_check.clone(),
        extra: current.extra.clone(),
        ..LauncherSettings::default()
    };
    let newest = matches!(hw.gpu_gen.as_str(), "RDNA4" | "RDNA3");
    if newest {
        s.upscaler = "FSR 4".into();
    }
    match CardTier::of(hw) {
        CardTier::Small => {}
        CardTier::Medium => {
            s.quality = "Auto".into();
            s.resolution = "Auto".into();
            s.shadows = "1536px (med)".into();
            s.near_mode = "Smart".into();
        }
        CardTier::Large => {
            s.quality = "Auto".into();
            s.resolution = "Auto".into();
            s.shadows = "2048px".into();
            s.near_mode = "Smart".into();
            s.upscale_quality = "Quality".into();
        }
    }
    s
}

pub fn inspect_paths(root: &Path, s: &LauncherSettings) -> PathsInfo {
    let custom_exe = detect_custom_exe();
    let custom_exists = custom_exe.exists();
    let stock_exe = root.join("victory.exe");
    let stock_exists = stock_exe.exists();

    let use_custom = s.binary != "Stock" && custom_exists;
    let active_exe = if use_custom { custom_exe.clone() } else { stock_exe.clone() };

    let version = fs::read_to_string(root.join("version.txt"))
        .map(|v| v.trim().to_string())
        .unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_string());
    let active_build_label = if use_custom { "Victory Dub (x86-64-v3)" } else { "victory.exe" }.to_string();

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

// ------------------------------------------------------------------- plan

pub fn build_tier_plan(root: &Path, hw: &HardwareInfo, s: &LauncherSettings) -> TierPlan {
    let cat = catalog();
    let mut env = cat.base_env();
    fn set(env: &mut BTreeMap<String, String>, k: &str, v: &str) {
        env.insert(k.to_string(), v.to_string());
    }

    // Lighting
    match s.lighting.as_str() {
        "Stock" => set(&mut env, "VICTORY_AMBIENT", "1.0"),
        "Bright Night" => {
            set(&mut env, "VICTORY_AMBIENT", "1.6");
            set(&mut env, "VICTORY_AMBIENT_AIR", "0.85");
            set(&mut env, "VICTORY_AMBIENT_REFLECT", "1.0");
            set(&mut env, "VICTORY_AMBIENT_SHADE", "0.95,0.75");
        }
        _ => {
            set(&mut env, "VICTORY_AMBIENT", "1.25");
            set(&mut env, "VICTORY_AMBIENT_AIR", "0.6");
            set(&mut env, "VICTORY_AMBIENT_REFLECT", "1.0");
            set(&mut env, "VICTORY_AMBIENT_SHADE", "0.7,0.5");
        }
    }

    // Paths and logging
    set(&mut env, "VICTORY_GAME_DIR", &s.game_dir);
    set(&mut env, "VICTORY_CACHE_DIR", &root.join("cache").to_string_lossy());
    set(&mut env, "VICTORY_DATA_DIR", &root.join("data").to_string_lossy());
    set(&mut env, "VICTORY_FIDELITYFX_DIR", &root.join("fidelityfx").to_string_lossy());
    set(&mut env, "VICTORY_LOG", "info");

    // Texture quality and card memory budgets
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
    let small_card = hw.vram_gb <= 10;
    match quality {
        "High" => {
            set(&mut env, "VICTORY_TEXTURE_MAX", "1024");
            set(&mut env, "VICTORY_CARD_BUFFERS_MB", "512");
            if small_card {
                // Loose windows stay out of VRAM so the texture pool keeps its
                // budget (no flat distant trees).
                set(&mut env, "VICTORY_TEXTURE_KEEP_PERCENT", "65");
                set(&mut env, "VICTORY_TEXTURE_ROOM_PERCENT", "78");
                set(&mut env, "VICTORY_CARD_ROOM_FOR_TARGETS_MB", "1024");
                set(&mut env, "VICTORY_WINDOWS_BAR_MB", "0");
                set(&mut env, "VICTORY_CARD_WINDOWS_MB", "0");
            }
        }
        "Medium" => {
            set(&mut env, "VICTORY_TEXTURE_MAX", "1024");
            set(&mut env, "VICTORY_TEXTURE_ROOM_PERCENT", if small_card { "78" } else { "90" });
            set(&mut env, "VICTORY_TEXTURE_KEEP_PERCENT", if small_card { "65" } else { "80" });
            set(&mut env, "VICTORY_CARD_BUFFERS_MB", if small_card { "512" } else { "1024" });
            set(&mut env, "VICTORY_CARD_WINDOWS_MB", if small_card { "0" } else { "768" });
            set(&mut env, "VICTORY_CARD_WINDOWS_PERCENT", "70");
            set(&mut env, "VICTORY_CARD_ROOM_FOR_TARGETS_MB", if small_card { "1024" } else { "1280" });
            if small_card {
                set(&mut env, "VICTORY_WINDOWS_BAR_MB", "0");
            }
        }
        _ => {
            // 8 GB: idle textures leave earlier (keep 65 < room 78) so pool
            // slots keep turning over.
            set(&mut env, "VICTORY_TEXTURE_MAX", "1024");
            set(&mut env, "VICTORY_TEXTURE_KEEP_PERCENT", "65");
            set(&mut env, "VICTORY_TEXTURE_ROOM_PERCENT", "78");
            set(&mut env, "VICTORY_TEXTURE_STAGE_MB", "64");
            set(&mut env, "VICTORY_CARD_BUFFERS_MIN_KB", "128");
            set(&mut env, "VICTORY_CARD_BUFFERS_MB", "512");
            set(&mut env, "VICTORY_CARD_ROOM_FOR_TARGETS_MB", "1024");
            set(&mut env, "VICTORY_SEGMENT_TIGHT", "80");
            set(&mut env, "VICTORY_WINDOWS_BAR_MB", "0");
            set(&mut env, "VICTORY_CARD_WINDOWS_MB", "0");
            set(&mut env, "VICTORY_CARD_WINDOWS_PERCENT", "65");
        }
    }

    // System RAM
    let big_ram = hw.ram_gb >= 24;
    if big_ram {
        set(&mut env, "VICTORY_FILE_PHYSICAL", "0");
        // Standby cache can push available physical memory low with plenty of
        // commit left: use the physical-only line so the sweep does not wipe pools.
        set(&mut env, "VICTORY_PRESSURE_PHYSICAL", "1");
        set(&mut env, "VICTORY_WINDOW_IDLE_MS", "6000");
        set(&mut env, "VICTORY_WINDOW_BUDGET_MB", "512");
    } else {
        set(&mut env, "VICTORY_FILE_PHYSICAL", "1");
        set(&mut env, "VICTORY_WINDOW_IDLE_MS", "2000");
        set(&mut env, "VICTORY_WINDOW_BUDGET_MB", "96");
    }
    set(&mut env, "VICTORY_LIST_IDLE_MOST", if big_ram { "512" } else { "384" });
    set(&mut env, "VICTORY_LIST_IDLE_TRIM_S", "30");
    set(&mut env, "VICTORY_LATE_WAIT_LISTS", "384");
    set(&mut env, "VICTORY_SNAPSHOT_POOL", "24");
    set(&mut env, "VICTORY_STAGING_MAX_MB", "96");
    set(&mut env, "VICTORY_STAGING_IDLE_MS", "1000");
    set(&mut env, "VICTORY_CARD_WINDOW_IDLE_MS", "30000");
    set(&mut env, "VICTORY_READ_KEEP_MB", "8");
    set(&mut env, "VICTORY_SEND_SPARE_MB", if big_ram { "512" } else { "128" });
    set(&mut env, "VICTORY_TEXTURE_DUE_CURSOR", "1");
    set(&mut env, "VICTORY_MEMORY_PEEL", "2");
    set(&mut env, "VICTORY_MEMORY_UINT4", "1");
    set(&mut env, "VICTORY_SHADER_OPT", "127");
    set(&mut env, "VICTORY_LEGACY_MUL_PLAIN", "1");
    set(&mut env, "VICTORY_TITLE_AFFINITY", "ignore");
    // `VICTORY_EARLY_ALL` stays unset: it loads every pipeline at start
    // (+1.6 GB VRAM, +7 GB RAM on 8 GB cards).

    // CPU threads
    let t = hw.threads;
    set(&mut env, "VICTORY_LANE_CORE", "1");
    if t > 16 {
        set(&mut env, "VICTORY_PIPELINE_WORKERS", &(t / 4).min(6).to_string());
        set(&mut env, "VICTORY_THIN_THREADS", "6");
        set(&mut env, "VICTORY_LAND_THREADS", "3");
    } else {
        set(&mut env, "VICTORY_PIPELINE_WORKERS", "2");
        set(&mut env, "VICTORY_THIN_THREADS", if t >= 16 { "6" } else { "4" });
        set(&mut env, "VICTORY_LAND_THREADS", if t >= 16 { "3" } else { "2" });
        if t < 12 {
            set(&mut env, "VICTORY_JOIN_PARTS", "12");
        }
    }
    if t <= 12 {
        set(&mut env, "VICTORY_HELPER_PRIORITY", "0");
        set(&mut env, "VICTORY_SUBMIT_FRAMES", "1");
    }

    // Console profile, resolution and ultrawide. `VICTORY_FSR_4K` (FSR to
    // 4K output) is on in the base; a Series S profile, a custom size or no
    // upscaler turn it off.
    let console_label = if strip_paren_hint(&s.console) == "Series X" { "Series X" } else { "Series S" };
    let console = if console_label == "Series X" { "series-x" } else { "series-s" };
    if console == "series-s" {
        set(&mut env, "VICTORY_FSR_4K", "0");
    }
    let natural = if console == "series-x" { "4K" } else { "1080p" };
    let uw_dll = root.join("ultrawide").join("vi-ultrawide.dll");
    let custom_size = if s.ultrawide != "Off" && hw.is_ultrawide && uw_dll.exists() {
        Some(format!("{}x{}", hw.screen_width, hw.screen_height))
    } else if matches!(s.resolution.as_str(), "1080p" | "1440p" | "4K") && s.resolution != natural && uw_dll.exists() {
        Some(
            match s.resolution.as_str() {
                "4K" => "3840x2160",
                "1440p" => "2560x1440",
                _ => "1920x1080",
            }
            .to_string(),
        )
    } else {
        None
    };
    let is_custom = custom_size.is_some();
    let res_label = if let Some(size) = custom_size {
        set(&mut env, "VICTORY_DISPLAY_MODE", &size);
        set(&mut env, "VICTORY_ULTRAWIDE_DLL", &uw_dll.to_string_lossy());
        set(&mut env, "VICTORY_FSR_4K", "0");
        size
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
        set(&mut env, "VICTORY_DISPLAY_MODE", mode_str);
        if matches!(dm, "720p" | "936p") {
            set(&mut env, "VICTORY_OUTPUT", mode_str);
            dm.to_string()
        } else {
            natural.to_string()
        }
    };

    // Upscaler
    let newest = matches!(hw.gpu_gen.as_str(), "RDNA4" | "RDNA3");
    let fsr4_ok = matches!(hw.gpu_gen.as_str(), "RDNA4" | "RDNA3" | "RDNA2");
    let mut up = strip_paren_hint(&s.upscaler);
    if up == "Auto" {
        up = if newest { "FSR 4" } else { "FSR 3" }.into();
    }
    if up == "FSR 4" && !fsr4_ok {
        up = "FSR 3".into();
    }
    let scale_val = match s.upscale_quality.as_str() {
        "Performance" => Some("0.5"),
        "Balanced" => Some("0.588"),
        _ => None,
    };
    if up == "Off" {
        set(&mut env, "VICTORY_FSR_4K", "0");
        set(&mut env, "VICTORY_FSR_PC", "0");
        if let Some(sv) = scale_val {
            set(&mut env, "VICTORY_RENDER_SCALE", sv);
        }
    } else {
        if up == "FSR 3" {
            set(&mut env, "VICTORY_FSR_VERSION", "3");
        }
        if s.fsr_sharp.trim().parse::<f32>().is_ok_and(|sh| sh.is_finite() && sh > 0.0) {
            set(&mut env, "VICTORY_FSR_SHARP", s.fsr_sharp.trim());
        }
        if env.get("VICTORY_FSR_4K").map(String::as_str) != Some("0") {
            set(&mut env, "VICTORY_FSR_4K", &s.upscale_quality.to_lowercase());
        } else if console == "series-s" && !is_custom {
            if let Some(sv) = scale_val {
                set(&mut env, "VICTORY_FFX_SCALE", sv);
                set(&mut env, "VICTORY_RENDER_SCALE", sv);
            }
        }
    }

    // Frame generation and pacing
    let mut fg = strip_paren_hint(&s.frame_gen);
    if fg == "Auto" {
        fg = if newest { "FSR 4 FG" } else { "FSR 3 FG" }.into();
    }
    if fg == "FSR 4 FG" && !fsr4_ok {
        fg = "FSR 3 FG".into();
    }
    if up == "Off" || is_custom {
        fg = "Off".into();
    }
    let uncapped = matches!(s.frame_rate.as_str(), "Uncapped (unstable)" | "Uncapped");
    set(&mut env, "VICTORY_FRAME_INTERVAL_MS", if uncapped { "16.667" } else { "33.333" });
    set(&mut env, "VICTORY_VSYNC", "0");
    set(&mut env, "VICTORY_ALLOW_TEARING", "1");

    // Ray tracing (software); BVH skipping only applies with it off.
    let rt_on = s.ray_tracing == "Software";
    if rt_on {
        set(&mut env, "VICTORY_BVH_BUILDER", "1");
    }

    set(&mut env, "VICTORY_WINDOW_MODE", if s.window == "Borderless" { "borderless" } else { "windowed" });
    if s.mouse == "Off" {
        set(&mut env, "VICTORY_KBM_PC", "0");
    } else if s.mouse_sens.trim().parse::<f32>().is_ok_and(|ms| ms.is_finite() && ms > 0.0) {
        set(&mut env, "VICTORY_MOUSE_SENS", s.mouse_sens.trim());
    }
    if s.overlay == "Off" {
        set(&mut env, "VICTORY_PANEL", "0");
    }
    if s.skip_intro == "On" {
        set(&mut env, "VICTORY_SKIP_INTRO", "1");
    }
    if s.prompts == "PC Keys" {
        set(&mut env, "VICTORY_PROMPTS", "keys");
    }

    // World detail
    if let Some(sh) = match_prefix_value(&s.shadows, &["1024", "1280", "1536", "2048"]) {
        set(&mut env, "VICTORY_LOW_SHADOWS", sh);
    }
    if let Some(lod) = match_prefix_value(&s.lod_scale, &["0.75", "0.5", "0.35"]) {
        set(&mut env, "VICTORY_LOD_SCALE", lod);
    }
    if let Some(sc) = match_prefix_value(&s.small_cull, &["1.5", "2.0", "3.0"]) {
        set(&mut env, "VICTORY_SMALL_CULL", sc);
    }
    if let Some(vl) = match_prefix_value(&s.vehicle_lod_bias, &["0.5", "1.0"]) {
        set(&mut env, "VICTORY_VEHICLE_LOD_BIAS", vl);
    }

    // Near culling and shadow budget (byte-checked on build 1.0.2.1)
    let near: &[(&str, &str)] = match s.near_mode.as_str() {
        "Smart" => &[
            ("VICTORY_NEAR_LAMPS", "4"),
            ("VICTORY_NEAR_SUN", "100"),
            ("VICTORY_NEAR_BEHIND", "1"),
            ("VICTORY_NEAR_FAST", "1"),
            ("VICTORY_NEAR_AHEAD", "1"),
        ],
        "Balanced" => &[
            ("VICTORY_NEAR_LAMPS", "2"),
            ("VICTORY_NEAR_SUN", "75"),
            ("VICTORY_NEAR_BEHIND", "1"),
            ("VICTORY_NEAR_FAST", "1"),
            ("VICTORY_NEAR_AHEAD", "1"),
            ("VICTORY_NEAR_FAR", "0.35"),
        ],
        "Aggressive" => &[
            ("VICTORY_NEAR_LAMPS", "4"),
            ("VICTORY_NEAR_SUN", "100"),
            ("VICTORY_NEAR_BEHIND", "1"),
            ("VICTORY_NEAR_FAST", "1"),
            ("VICTORY_NEAR_AHEAD", "1"),
            ("VICTORY_NEAR_CAP", "150"),
            ("VICTORY_NEAR_WATER", "300"),
            ("VICTORY_NEAR_ROADS", "0.6"),
            ("VICTORY_NEAR_DISTANCE", "0.4"),
            ("VICTORY_NEAR_FAR", "0.02"),
        ],
        _ => &[],
    };
    for (k, v) in near {
        set(&mut env, k, v);
    }
    if matches!(s.near_mode.as_str(), "Balanced" | "Aggressive") {
        env.remove("VICTORY_LOD_SCALE");
    }

    // Performance mode
    if s.performance == "On" {
        set(&mut env, "VICTORY_TEXTURE_MAX", "512");
        set(&mut env, "VICTORY_FSR_4K", "0");
        set(&mut env, "VICTORY_STAGING_MAX_MB", "96");
        set(&mut env, "VICTORY_READ_KEEP_MB", "8");
        set(&mut env, "VICTORY_WINDOWS_BAR_MB", "0");
        set(&mut env, "VICTORY_CARD_WINDOWS_MB", "0");
        if quality == "Low" {
            set(&mut env, "VICTORY_TEXTURE_ROOM_PERCENT", "56");
            set(&mut env, "VICTORY_TEXTURE_KEEP_PERCENT", "45");
            set(&mut env, "VICTORY_CARD_BUFFERS_MB", "512");
            set(&mut env, "VICTORY_SEGMENT_TIGHT", "78");
        }
        if console == "series-x" && up != "Off" {
            fg = "Off".into();
        }
    }
    set(
        &mut env,
        "VICTORY_FIDELITYFX_FRAMEGEN",
        match fg.as_str() {
            "FSR 3 FG" => "1",
            "FSR 4 FG" => "4",
            _ => "0",
        },
    );

    // Catalog switches
    for flag in &cat.flags {
        if !s.is_on(&flag.id) || (flag.id == "bvh_skip" && rt_on) {
            continue;
        }
        for (k, v) in &flag.env {
            set(&mut env, k, v);
        }
        if flag.id == "anti_stutter" && big_ram {
            set(&mut env, "VICTORY_KEEP_RAM_GB", "12");
        }
    }

    // Extra (KEY=VAL; KEY2=VAL2), last
    for (key, value) in parse_extra(&s.extra) {
        env.insert(key, value);
    }

    let upscaler_resolved = if is_custom {
        "Game Upscaler".to_string()
    } else if up == "Off" {
        "Off".to_string()
    } else {
        format!("{up} {}", s.upscale_quality)
    };
    let mut parts = vec![
        format!("{quality} ({}px)", env.get("VICTORY_TEXTURE_MAX").map(String::as_str).unwrap_or("1024")),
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

/// The well-formed `VICTORY_*` / `MIMALLOC_*` pairs of an `Extra=` value.
pub fn parse_extra(extra: &str) -> Vec<(String, String)> {
    extra
        .split(';')
        .filter_map(|part| part.trim().split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .filter(|(k, _)| {
            (k.starts_with("VICTORY_") || k.starts_with("MIMALLOC_"))
                && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
        .collect()
}

fn match_prefix_value<'a>(input: &str, allowed: &[&'a str]) -> Option<&'a str> {
    let trimmed = input.trim();
    allowed.iter().copied().find(|val| trimmed.starts_with(val))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_parses_and_ids_are_unique() {
        let cat = catalog();
        let mut ids: Vec<&str> = cat.flags.iter().map(|f| f.id.as_str()).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n, "duplicate switch id");
        for f in &cat.flags {
            assert!(cat.categories.contains(&f.category), "{}: unknown category", f.id);
            assert!(
                ["rec", "base", "exp", "flat", "risk", "diag"].contains(&f.status.as_str()),
                "{}: unknown status",
                f.id
            );
            assert!(!f.env.is_empty(), "{}: sets nothing", f.id);
            for t in [&f.pt, &f.en] {
                assert!(!t.name.is_empty() && !t.does.is_empty(), "{}: missing text", f.id);
            }
        }
    }

    #[test]
    fn extra_moves_into_switches() {
        let ini = "Extra=VICTORY_RAYMISS_KEEP=1;VICTORY_HEAP_TWIN=1;VICTORY_TAKE_BLOCKS=1;\
                   VICTORY_STREAM_BOUND=1;VICTORY_WINDOW_TAILS=1;VICTORY_MAP_ONCE=1";
        let s = parse_ini(ini);
        assert!(s.is_on("heap_twin"));
        assert!(s.is_on("take_blocks"));
        // WINDOW_KB comes from the base, so the switch is whole.
        assert!(s.is_on("stream_bound"));
        // Only one of the pack's five: it stays in Extra.
        assert_eq!(s.extra, "VICTORY_RAYMISS_KEEP=1;VICTORY_MAP_ONCE=1");
    }

    #[test]
    fn legacy_keys_and_switches_line() {
        let old = parse_ini("BvhSkip=Off\nHeapRecheck=On\nScopedBarriers=Off\n");
        assert!(!old.is_on("bvh_skip"));
        assert!(!old.is_on("skip_heap_recheck"));
        assert!(!old.is_on("scoped_barriers"));
        assert!(old.is_on("take_blocks"), "defaults stay");

        let new = parse_ini("Switches=heap_twin\nBvhSkip=On\n");
        assert!(new.is_on("heap_twin"));
        assert!(!new.is_on("bvh_skip"), "Switches= wins over the old keys");
        assert!(!new.is_on("take_blocks"));
    }

    fn card(vram_gb: u64, gpu_gen: &str) -> HardwareInfo {
        HardwareInfo {
            cpu: String::new(),
            threads: 16,
            gpu: String::new(),
            gpu_gen: gpu_gen.into(),
            vram_gb,
            ram_gb: 32,
            os_name: String::new(),
            os_build: String::new(),
            screen_width: 1920,
            screen_height: 1080,
            is_ultrawide: false,
            warning: String::new(),
        }
    }

    #[test]
    fn recommended_follows_the_card() {
        let mut cur = LauncherSettings::default();
        cur.game_dir = "G".into();
        cur.extra = "VICTORY_X=1".into();

        // 8 GB RDNA2: exactly the measured profile.
        let small = recommended_preset(&cur, &card(8, "RDNA2"));
        assert_eq!(render_ini(&small), render_ini(&cur));
        assert!(CardTier::of(&card(8, "RDNA2")).measured());
        // Unknown VRAM falls back to the measured profile.
        assert_eq!(CardTier::of(&card(0, "Unknown")), CardTier::Small);

        let mid = recommended_preset(&cur, &card(12, "RDNA3"));
        assert_eq!((mid.quality.as_str(), mid.upscaler.as_str()), ("Auto", "FSR 4"));
        assert_eq!(mid.game_dir, "G");
        assert_eq!(mid.extra, "VICTORY_X=1");

        let big = recommended_preset(&cur, &card(16, "RDNA2"));
        assert_eq!(big.shadows, "2048px");
        assert_eq!(big.upscaler, "FSR 3", "FSR 4 stays opt-in on RDNA2");
        assert!(!CardTier::of(&card(16, "RDNA2")).measured());
    }

    #[test]
    fn ini_round_trips() {
        let mut s = LauncherSettings::default();
        s.switches.insert("heap_twin".into(), true);
        s.switches.insert("bvh_skip".into(), false);
        s.extra = "VICTORY_X=1".into();
        let back = parse_ini(&render_ini(&s));
        assert_eq!(back.switches, s.switches);
        assert_eq!(back.extra, s.extra);
    }
}
