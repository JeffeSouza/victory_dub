use serde::Serialize;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionMetric {
    pub stamp: String,
    pub label: String,
    pub avg_fps: f64,
    pub median_fps: f64,
    pub low_1pct_fps: f64,
    pub range_low_fps: f64,
    pub range_high_fps: f64,
    pub duration_s: f64,
    pub gameplay_frames: usize,
    pub peak_vram_mb: u32,
    pub vram_budget_mb: u32,
    pub peak_shared_mb: u32,
    pub framegen_on: bool,
    pub pc_prompts_active: bool,
    pub summary: String,
    pub rating: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetrySummary {
    pub latest: Option<SessionMetric>,
    pub recent: Vec<SessionMetric>,
    pub total_sessions: usize,
}

pub fn load_telemetry(root: &Path) -> TelemetrySummary {
    let logs_dir = root.join("logs");
    let Ok(entries) = fs::read_dir(&logs_dir) else {
        return TelemetrySummary {
            latest: None,
            recent: Vec::new(),
            total_sessions: 0,
        };
    };

    let mut stamps: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if let Some(rest) = name.strip_prefix("frames-") {
            if let Some(stamp) = rest.strip_suffix(".csv") {
                if entry.metadata().map(|m| m.len()).unwrap_or(0) > 64 {
                    stamps.push((stamp.to_string(), entry.path()));
                }
            }
        }
    }
    stamps.sort_by(|a, b| b.0.cmp(&a.0));
    let total_sessions = stamps.len();

    let mut recent = Vec::new();
    for (stamp, csv_path) in stamps.into_iter().take(8) {
        if let Some(metric) = parse_session(&logs_dir, &stamp, &csv_path) {
            if metric.gameplay_frames >= 30 || metric.duration_s >= 5.0 {
                recent.push(metric);
            }
        }
        if recent.len() >= 5 {
            break;
        }
    }

    let latest = recent.first().cloned();
    TelemetrySummary {
        latest,
        recent,
        total_sessions,
    }
}

fn parse_session(logs_dir: &Path, stamp: &str, csv_path: &Path) -> Option<SessionMetric> {
    let file = File::open(csv_path).ok()?;
    let reader = BufReader::new(file);

    let mut gameplay_dts = Vec::<f64>::new();
    let mut all_dts = Vec::<f64>::new();
    let mut duration_s = 0.0f64;

    for (idx, line) in reader.lines().enumerate() {
        let Ok(line) = line else { continue };
        if idx == 0 {
            continue;
        }
        let mut parts = line.split(',');
        let elapsed: f64 = match parts.next().and_then(|s| s.trim().parse().ok()) {
            Some(v) => v,
            None => continue,
        };
        let dt_ms: f64 = match parts.next().and_then(|s| s.trim().parse().ok()) {
            Some(v) => v,
            None => continue,
        };
        let draws: u32 = parts
            .next()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);

        if elapsed > duration_s {
            duration_s = elapsed;
        }
        if dt_ms >= 2.0 && dt_ms <= 1500.0 {
            all_dts.push(dt_ms);
            if draws >= 100 {
                gameplay_dts.push(dt_ms);
            }
        }
    }

    let used = if gameplay_dts.len() >= 30 {
        gameplay_dts
    } else {
        all_dts
    };
    if used.len() < 15 {
        return None;
    }

    let n = used.len();
    let mean_dt: f64 = used.iter().sum::<f64>() / n as f64;
    let avg_fps = round1(1000.0 / mean_dt.max(1.0));

    let mut sorted = used;
    sorted.sort_by(|a, b| a.total_cmp(b));

    let median_dt = sorted[n / 2];
    let median_fps = round1(1000.0 / median_dt.max(1.0));

    let p10_dt = sorted[((n as f64) * 0.15) as usize];
    let p90_dt = sorted[(((n as f64) * 0.85) as usize).min(n - 1)];
    let range_high_fps = round1(1000.0 / p10_dt.max(1.0));
    let range_low_fps = round1(1000.0 / p90_dt.max(1.0));

    let low_count = (n / 100).max(1);
    let worst_slice = &sorted[n - low_count..];
    let low_1pct_dt: f64 = worst_slice.iter().sum::<f64>() / worst_slice.len() as f64;
    let low_1pct_fps = round1(1000.0 / low_1pct_dt.max(1.0));

    let (peak_vram_mb, vram_budget_mb, peak_shared_mb, pc_prompts_active) =
        parse_run_log(&logs_dir.join(format!("run-{stamp}.log")));
    let (summary, framegen_on) = parse_settings_txt(&logs_dir.join(format!("settings-{stamp}.txt")));

    let effective = if avg_fps >= 35.0 {
        "SMOOTH"
    } else if avg_fps >= 27.0 {
        "PLAYABLE 30"
    } else if avg_fps >= 20.0 {
        "PLAYABLE"
    } else {
        "BELOW PLAYABLE"
    };

    Some(SessionMetric {
        stamp: stamp.to_string(),
        label: format_stamp(stamp),
        avg_fps,
        median_fps,
        low_1pct_fps,
        range_low_fps,
        range_high_fps,
        duration_s: round1(duration_s),
        gameplay_frames: n,
        peak_vram_mb,
        vram_budget_mb,
        peak_shared_mb,
        framegen_on,
        pc_prompts_active,
        summary,
        rating: effective.to_string(),
    })
}

fn parse_run_log(path: &Path) -> (u32, u32, u32, bool) {
    let Ok(file) = File::open(path) else {
        return (0, 0, 0, false);
    };
    let reader = BufReader::with_capacity(64 * 1024, file);
    let mut peak_vram = 0u32;
    let mut budget = 0u32;
    let mut peak_shared = 0u32;
    let mut prompts = false;

    for line in reader.lines().flatten() {
        if !prompts && line.contains("key caps drawn into the icon movie") {
            prompts = true;
        }
        if line.contains("gpu memory heartbeat") {
            if let Some(v) = extract_u32(&line, "vram_mb=") {
                if v > peak_vram {
                    peak_vram = v;
                }
            }
            if let Some(b) = extract_u32(&line, "vram_budget_mb=") {
                if b > 0 {
                    budget = b;
                }
            }
            if let Some(s) = extract_u32(&line, "shared_mb=") {
                if s > peak_shared {
                    peak_shared = s;
                }
            }
        }
    }
    (peak_vram, budget, peak_shared, prompts)
}

fn parse_settings_txt(path: &Path) -> (String, bool) {
    let Ok(text) = fs::read_to_string(path) else {
        return (String::new(), false);
    };
    let mut lines = text.lines();
    let _hw = lines.next();
    let summary = lines.next().unwrap_or("").trim().to_string();
    let framegen_on = text.contains("VICTORY_FIDELITYFX_FRAMEGEN=1")
        || text.contains("VICTORY_FIDELITYFX_FRAMEGEN=4");
    (summary, framegen_on)
}

fn extract_u32(line: &str, key: &str) -> Option<u32> {
    let idx = line.find(key)?;
    let rest = &line[idx + key.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn format_stamp(stamp: &str) -> String {
    // 20261130-211206 -> 30/11 21:12
    if stamp.len() >= 15 {
        let day = &stamp[6..8];
        let month = &stamp[4..6];
        let hour = &stamp[9..11];
        let min = &stamp[11..13];
        return format!("{day}/{month} {hour}:{min}");
    }
    stamp.to_string()
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}
