//! What the last sessions measured, read from the game folder's `logs\`:
//! `frames-*.csv` (frame time and draws per frame), `run-*.log` (memory
//! heartbeats, errors) and `settings-*.txt` (what the launcher applied).
//!
//! Frame times are compared within draw-count bins: the heavy city draws
//! 8–9k a frame, light areas a few thousand, so one overall average mixes
//! routes rather than measuring a change.

use serde::Serialize;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

/// Frames with fewer draws are loading screens and menus.
const GAMEPLAY_DRAWS: u32 = 100;
/// A bin needs this many frames to be shown.
const BIN_MIN_FRAMES: usize = 30;
const BINS: &[(u32, u32, &str)] = &[
    (GAMEPLAY_DRAWS, 3000, "<3k"),
    (3000, 5000, "3–5k"),
    (5000, 7000, "5–7k"),
    (7000, 9000, "7–9k"),
    (9000, u32::MAX, "9k+"),
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawBin {
    pub label: String,
    pub frames: usize,
    pub median_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionMetric {
    pub stamp: String,
    pub label: String,
    pub duration_s: f64,
    pub gameplay_frames: usize,
    pub median_ms: f64,
    pub median_fps: f64,
    pub low_1pct_fps: f64,
    /// Frames over 100 ms per minute of gameplay.
    pub slow_per_min: f64,
    pub bins: Vec<DrawBin>,
    pub median_vram_mb: u32,
    pub peak_vram_mb: u32,
    pub vram_budget_mb: u32,
    pub median_shared_mb: u32,
    pub errors: u32,
    pub framegen_on: bool,
    pub summary: String,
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
    let mut stamps: Vec<(String, PathBuf)> = Vec::new();
    if let Ok(entries) = fs::read_dir(&logs_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let Some(stamp) = name.strip_prefix("frames-").and_then(|r| r.strip_suffix(".csv")) else {
                continue;
            };
            if entry.metadata().map(|m| m.len()).unwrap_or(0) > 64 {
                stamps.push((stamp.to_string(), entry.path()));
            }
        }
    }
    stamps.sort_by(|a, b| b.0.cmp(&a.0));
    let total_sessions = stamps.len();

    let recent: Vec<SessionMetric> = stamps
        .iter()
        .take(10)
        .filter_map(|(stamp, csv)| cached_session(&logs_dir, stamp, csv))
        .take(6)
        .collect();
    TelemetrySummary {
        latest: recent.first().cloned(),
        recent,
        total_sessions,
    }
}

/// Length and change time of a file: a session is read again only when one
/// of its files changed. A long session's run log reaches hundreds of MB,
/// and reading it on every refresh froze the launcher.
type FileStamp = Option<(u64, SystemTime)>;

fn file_stamp(path: &Path) -> FileStamp {
    let m = fs::metadata(path).ok()?;
    Some((m.len(), m.modified().ok()?))
}

type SessionKey = (FileStamp, FileStamp, FileStamp);

fn cached_session(logs_dir: &Path, stamp: &str, csv_path: &Path) -> Option<SessionMetric> {
    static CACHE: OnceLock<Mutex<HashMap<String, (SessionKey, Option<SessionMetric>)>>> = OnceLock::new();
    let key = (
        file_stamp(csv_path),
        file_stamp(&logs_dir.join(format!("run-{stamp}.log"))),
        file_stamp(&logs_dir.join(format!("settings-{stamp}.txt"))),
    );
    let cache = CACHE.get_or_init(Default::default);
    if let Some((k, v)) = cache.lock().unwrap().get(stamp)
        && *k == key
    {
        return v.clone();
    }
    let parsed = parse_session(logs_dir, stamp, csv_path);
    cache.lock().unwrap().insert(stamp.to_string(), (key, parsed.clone()));
    parsed
}

fn parse_session(logs_dir: &Path, stamp: &str, csv_path: &Path) -> Option<SessionMetric> {
    let reader = BufReader::new(File::open(csv_path).ok()?);
    let mut frames: Vec<(f64, u32)> = Vec::new();
    let mut duration_s = 0.0f64;

    for line in reader.lines().skip(1).map_while(Result::ok) {
        let mut parts = line.split(',');
        let Some(elapsed) = parts.next().and_then(|s| s.trim().parse::<f64>().ok()) else { continue };
        let Some(dt_ms) = parts.next().and_then(|s| s.trim().parse::<f64>().ok()) else { continue };
        let draws: u32 = parts.next().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        duration_s = duration_s.max(elapsed);
        if draws >= GAMEPLAY_DRAWS && (2.0..=1500.0).contains(&dt_ms) {
            frames.push((dt_ms, draws));
        }
    }
    if frames.len() < BIN_MIN_FRAMES {
        return None;
    }

    let mut dts: Vec<f64> = frames.iter().map(|f| f.0).collect();
    dts.sort_by(f64::total_cmp);
    let n = dts.len();
    let median_ms = dts[n / 2];
    let worst = &dts[n - (n / 100).max(1)..];
    let low_1pct_ms = worst.iter().sum::<f64>() / worst.len() as f64;
    let minutes = dts.iter().sum::<f64>() / 60_000.0;
    let slow = dts.iter().filter(|dt| **dt > 100.0).count();

    let bins = BINS
        .iter()
        .filter_map(|(lo, hi, label)| {
            let mut in_bin: Vec<f64> = frames
                .iter()
                .filter(|(_, d)| d >= lo && d < hi)
                .map(|(dt, _)| *dt)
                .collect();
            if in_bin.len() < BIN_MIN_FRAMES {
                return None;
            }
            in_bin.sort_by(f64::total_cmp);
            Some(DrawBin {
                label: label.to_string(),
                frames: in_bin.len(),
                median_ms: round1(in_bin[in_bin.len() / 2]),
            })
        })
        .collect();

    let log = parse_run_log(&logs_dir.join(format!("run-{stamp}.log")));
    let (summary, framegen_on) = parse_settings_txt(&logs_dir.join(format!("settings-{stamp}.txt")));

    Some(SessionMetric {
        stamp: stamp.to_string(),
        label: format_stamp(stamp),
        duration_s: round1(duration_s),
        gameplay_frames: n,
        median_ms: round1(median_ms),
        median_fps: round1(1000.0 / median_ms.max(1.0)),
        low_1pct_fps: round1(1000.0 / low_1pct_ms.max(1.0)),
        slow_per_min: if minutes > 0.0 { round1(slow as f64 / minutes) } else { 0.0 },
        bins,
        median_vram_mb: median_u32(log.vram),
        peak_vram_mb: log.peak_vram,
        vram_budget_mb: log.budget,
        median_shared_mb: median_u32(log.shared),
        errors: log.errors,
        framegen_on,
        summary,
    })
}

#[derive(Default)]
struct RunLog {
    vram: Vec<u32>,
    shared: Vec<u32>,
    peak_vram: u32,
    budget: u32,
    errors: u32,
}

fn parse_run_log(path: &Path) -> RunLog {
    let mut out = RunLog::default();
    let Ok(file) = File::open(path) else { return out };
    let mut reader = BufReader::with_capacity(256 * 1024, file);
    let mut buf: Vec<u8> = Vec::with_capacity(512);
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&buf);
        if line.contains(" ERROR ") || line.contains("DEVICE_REMOVED") || line.contains("device removed") {
            out.errors += 1;
        }
        if !line.contains("gpu memory heartbeat") {
            continue;
        }
        if let Some(v) = extract_u32(&line, "vram_mb=") {
            out.vram.push(v);
            out.peak_vram = out.peak_vram.max(v);
        }
        if let Some(b) = extract_u32(&line, "vram_budget_mb=").filter(|b| *b > 0) {
            out.budget = b;
        }
        if let Some(s) = extract_u32(&line, "shared_mb=") {
            out.shared.push(s);
        }
    }
    out
}

fn parse_settings_txt(path: &Path) -> (String, bool) {
    let Ok(text) = fs::read_to_string(path) else {
        return (String::new(), false);
    };
    let summary = text.lines().nth(1).unwrap_or("").trim().to_string();
    let framegen_on = text.contains("VICTORY_FIDELITYFX_FRAMEGEN=1") || text.contains("VICTORY_FIDELITYFX_FRAMEGEN=4");
    (summary, framegen_on)
}

fn median_u32(mut v: Vec<u32>) -> u32 {
    if v.is_empty() {
        return 0;
    }
    v.sort_unstable();
    v[v.len() / 2]
}

fn extract_u32(line: &str, key: &str) -> Option<u32> {
    let rest = &line[line.find(key)? + key.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// `20261130-211206` -> `30/11 21:12`.
fn format_stamp(stamp: &str) -> String {
    if stamp.len() >= 15 {
        return format!("{}/{} {}:{}", &stamp[6..8], &stamp[4..6], &stamp[9..11], &stamp[11..13]);
    }
    stamp.to_string()
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}
