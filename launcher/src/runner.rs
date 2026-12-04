use crate::config::{GAME_EXE_NAME, LauncherSettings, TITLE_ID, TierPlan, build_tier_plan, inspect_paths};
use crate::lang::tr;
use crate::hardware::{HardwareInfo, clean_stale_amd_hkids, running_victory_pids};
use chrono::Local;
use serde::Serialize;
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskProgress {
    pub active: bool,
    pub phase: String,
    pub step: u8,
    pub total_steps: u8,
    pub percent: f64,
    pub detail: String,
    pub log_line: String,
    pub done: bool,
    pub error: Option<String>,
}

pub fn apply_env(cmd: &mut Command, tier: &TierPlan) {
    for (k, _) in std::env::vars() {
        if k.starts_with("VICTORY_") || k.starts_with("MIMALLOC_") {
            cmd.env_remove(k);
        }
    }
    for (k, v) in &tier.env {
        cmd.env(k, v);
    }
}

pub fn run_shader_prep<F>(
    root: &Path,
    hw: &HardwareInfo,
    s: &LauncherSettings,
    cancel: Arc<AtomicBool>,
    mut emit: F,
) -> Result<(), String>
where
    F: FnMut(TaskProgress),
{
    let paths = inspect_paths(root, s);
    let exe = PathBuf::from(&paths.active_exe);
    if !exe.exists() {
        return Err(format!("{}: {}", tr("Executável não encontrado", "Executable not found"), exe.display()));
    }
    let game_dir = PathBuf::from(&s.game_dir);
    let game_exe = game_dir.join(GAME_EXE_NAME);
    if !game_exe.exists() {
        return Err(format!("{} ({GAME_EXE_NAME})", tr("Pasta do jogo inválida: falta", "Invalid game folder: missing")));
    }

    let tier = build_tier_plan(root, hw, s);
    let jobs = ((hw.threads * 2) / 3).max(2);

    // Step 1: translate shaders
    emit(TaskProgress {
        active: true,
        phase: tr("Traduzindo shaders", "Translating shaders"),
        step: 1,
        total_steps: 2,
        percent: 4.0,
        detail: tr("Verificando o cache de shaders (pula os já traduzidos)…", "Checking the shader cache (skips those already translated)…"),
        log_line: "Step 1/2: victory shaders ...".into(),
        done: false,
        error: None,
    });

    run_streaming_step(
        &exe,
        root,
        &tier,
        &[
            "shaders".to_string(),
            game_dir.join("shaders.rpf").to_string_lossy().to_string(),
            game_exe.to_string_lossy().to_string(),
        ],
        cancel.clone(),
        |line| {
            let pct = estimate_shader_percent(&line, 1);
            emit(TaskProgress {
                active: true,
                phase: tr("Traduzindo shaders", "Translating shaders"),
                step: 1,
                total_steps: 2,
                percent: pct,
                detail: line.clone(),
                log_line: line,
                done: false,
                error: None,
            });
        },
    )?;

    if cancel.load(Ordering::Relaxed) {
        return Err(tr("Preparação cancelada.", "Preparation cancelled."));
    }

    // Step 2: warm pipelines into host-pipelines.bin (PR #83)
    emit(TaskProgress {
        active: true,
        phase: tr("Compilando pipelines", "Building pipelines"),
        step: 2,
        total_steps: 2,
        percent: 55.0,
        detail: format!("{} ({jobs} threads)…", tr("Aquecendo a biblioteca de pipelines", "Warming the pipeline library")),
        log_line: format!("Step 2/2: victory warm --library --jobs {jobs}"),
        done: false,
        error: None,
    });

    run_streaming_step(
        &exe,
        root,
        &tier,
        &[
            "warm".to_string(),
            "--library".to_string(),
            "--jobs".to_string(),
            jobs.to_string(),
        ],
        cancel.clone(),
        |line| {
            let pct = estimate_shader_percent(&line, 2);
            emit(TaskProgress {
                active: true,
                phase: tr("Compilando pipelines", "Building pipelines"),
                step: 2,
                total_steps: 2,
                percent: pct,
                detail: line.clone(),
                log_line: line,
                done: false,
                error: None,
            });
        },
    )?;

    let hkid = clean_stale_amd_hkids(false);
    let clean_note = if hkid.cleaned > 0 {
        format!("{} · {} HKIDs", tr("Cache pronto, HKIDs limpos", "Cache ready, HKIDs cleaned"), hkid.cleaned)
    } else {
        tr("Cache de shaders pronto.", "Shader cache ready.")
    };

    emit(TaskProgress {
        active: false,
        phase: tr("Concluído", "Done"),
        step: 2,
        total_steps: 2,
        percent: 100.0,
        detail: clean_note.clone(),
        log_line: clean_note,
        done: true,
        error: None,
    });
    Ok(())
}

fn run_streaming_step<F>(
    exe: &Path,
    root: &Path,
    tier: &TierPlan,
    args: &[String],
    cancel: Arc<AtomicBool>,
    mut on_line: F,
) -> Result<(), String>
where
    F: FnMut(String),
{
    let mut cmd = Command::new(exe);
    cmd.current_dir(root)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    apply_env(&mut cmd, tier);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("{}: {e}", tr("Não foi possível executar o victory.exe", "Could not run victory.exe")))?;

    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        for line in reader.lines().flatten() {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(());
            }
            let clean = line.trim().to_string();
            if !clean.is_empty() {
                on_line(clean);
            }
        }
    }

    let status = child
        .wait()
        .map_err(|e| format!("{}: {e}", tr("Erro esperando o victory.exe", "Error waiting for victory.exe")))?;
    if !status.success() && !cancel.load(Ordering::Relaxed) {
        return Err(format!("{} {:?}", tr("victory.exe terminou com o código", "victory.exe exited with code"), status.code()));
    }
    Ok(())
}

fn estimate_shader_percent(line: &str, step: u8) -> f64 {
    if step == 1 {
        // e.g. "13000 shaders in the cache, 30 s" (typical total ~88,000)
        if let Some(first) = line.split_whitespace().next() {
            if let Ok(n) = first.parse::<f64>() {
                return (5.0 + (n / 88_000.0) * 45.0).clamp(6.0, 50.0);
            }
        }
        return 12.0;
    }
    // Step 2: e.g. "1200/4500 ..." or percentage
    for tok in line.split_whitespace() {
        if let Some((a, b)) = tok.split_once('/') {
            if let (Ok(x), Ok(y)) = (a.parse::<f64>(), b.parse::<f64>()) {
                if y > 0.0 {
                    return (55.0 + (x / y) * 43.0).clamp(55.0, 98.0);
                }
            }
        }
    }
    70.0
}

pub fn launch_game_only(
    root: &Path,
    hw: &HardwareInfo,
    s: &LauncherSettings,
) -> Result<String, String> {
    let paths = inspect_paths(root, s);
    let exe = PathBuf::from(&paths.active_exe);
    if !exe.exists() {
        return Err(format!("{}: {}", tr("Executável não encontrado", "Executable not found"), exe.display()));
    }
    let game_exe = PathBuf::from(&s.game_dir).join(GAME_EXE_NAME);
    if !game_exe.exists() {
        return Err(format!("{} ({GAME_EXE_NAME})", tr("Pasta do jogo inválida: falta", "Invalid game folder: missing")));
    }

    if !running_victory_pids().is_empty() {
        return Err(tr("O jogo (victory.exe) já está aberto.", "The game (victory.exe) is already running."));
    }

    clean_stale_amd_hkids(false);

    let mut tier = build_tier_plan(root, hw, s);
    let logs_dir = root.join("logs");
    let _ = fs::create_dir_all(&logs_dir);

    let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let log_file = logs_dir.join(format!("run-{stamp}.log"));
    let frames_file = logs_dir.join(format!("frames-{stamp}.csv"));
    tier.env.insert("VICTORY_LOG_FILE".into(), log_file.to_string_lossy().to_string());
    tier.env.insert("VICTORY_FRAME_TIMES_FILE".into(), frames_file.to_string_lossy().to_string());

    let mut settings_lines = vec![
        format!(
            "{} | {} threads | {} GB RAM | {} {} {} GB",
            hw.cpu, hw.threads, hw.ram_gb, hw.gpu, hw.gpu_gen, hw.vram_gb
        ),
        tier.summary.clone(),
        format!("console={}", tier.console),
        format!("exe={}", exe.display()),
    ];
    for (k, v) in &tier.env {
        settings_lines.push(format!("{k}={v}"));
    }
    let _ = fs::write(
        logs_dir.join(format!("settings-{stamp}.txt")),
        settings_lines.join("\r\n") + "\r\n",
    );

    apply_game_settings_xml(root, &tier, s);

    let mut cmd = Command::new(&exe);
    cmd.current_dir(root)
        .args([
            "run",
            "--console",
            &tier.console,
            &game_exe.to_string_lossy(),
            "--execute",
        ])
        .creation_flags(DETACHED_PROCESS);
    apply_env(&mut cmd, &tier);

    cmd.spawn()
        .map_err(|e| format!("{}: {e}", tr("Falha ao iniciar o victory.exe", "Failed to start victory.exe")))?;

    Ok(format!("{} ({})", tr("Jogo iniciado", "Game started"), paths.active_build_label))
}

pub fn kill_running_game() -> Result<usize, String> {
    let pids = running_victory_pids();
    if pids.is_empty() {
        return Ok(0);
    }
    let _ = Command::new("taskkill")
        .args(["/F", "/IM", "victory.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    clean_stale_amd_hkids(false);
    Ok(pids.len())
}

pub fn reset_shader_cache(root: &Path) -> Result<String, String> {
    if !running_victory_pids().is_empty() {
        return Err(tr("Feche o jogo antes de apagar o cache de shaders.", "Close the game before clearing the shader cache."));
    }
    let cache = root.join("cache");
    if !cache.exists() {
        return Err(tr("Não há cache de shaders para apagar.", "There is no shader cache to clear."));
    }
    let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let backup = root.join(format!("cache-old-{stamp}"));
    fs::rename(&cache, &backup)
        .map_err(|e| format!("{}: {e}", tr("Não foi possível mover o cache", "Could not move the cache")))?;
    Ok(format!("{} {}. {}", tr("Cache movido para", "Cache moved to"), backup.file_name().unwrap().to_string_lossy(), tr("Aqueça os shaders antes de jogar.", "Warm the shaders before playing.")))
}

pub fn import_save_zip(root: &Path, zip_path: &Path) -> Result<String, String> {
    // Use PowerShell Expand-Archive safely in a hidden process to preserve exact VIctory.ps1 backup logic
    let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let script = format!(
        r#"$ErrorActionPreference='Stop'
$Root = '{}'
$Zip = '{}'
$TitleId = '{}'
$slot = Join-Path $Root "data\$TitleId\saves\0009000000000001\00000000-0000-0000-0000-0000$($TitleId.ToLower())"
$tmp = Join-Path $env:TEMP "victory-save-{}"
try {{
  Expand-Archive -LiteralPath $Zip -DestinationPath $tmp -Force
  $dirs = @(Get-ChildItem -LiteralPath $tmp -Directory -Recurse | Where-Object Name -match '^(SARC\d+|Player)~')
  if (-not $dirs.Count) {{ throw 'Nenhum slot de save (SARC...~ ou Player~) encontrado no zip.' }}
  $backup = Join-Path $Root "data\save-backup-{}"
  if (Test-Path -LiteralPath $slot) {{ New-Item -ItemType Directory -Force $backup | Out-Null; Move-Item -LiteralPath $slot (Join-Path $backup 'slot') }}
  New-Item -ItemType Directory -Force $slot | Out-Null
  foreach ($x in $dirs) {{ Copy-Item -LiteralPath $x.FullName (Join-Path $slot $x.Name) -Recurse }}
  $storage = @(Get-ChildItem -LiteralPath $tmp -Directory -Recurse | Where-Object Name -eq 'storage') | Select-Object -First 1
  if ($storage) {{
    $to = Join-Path $Root "data\$TitleId\storage"
    if (Test-Path -LiteralPath $to) {{ New-Item -ItemType Directory -Force $backup | Out-Null; Move-Item -LiteralPath $to (Join-Path $backup 'storage') }}
    Copy-Item -LiteralPath $storage.FullName $to -Recurse
  }}
  Write-Output $dirs.Count
}} finally {{
  if (Test-Path -LiteralPath $tmp) {{ Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue }}
}}"#,
        root.to_string_lossy().replace('\'', "''"),
        zip_path.to_string_lossy().replace('\'', "''"),
        TITLE_ID,
        stamp,
        stamp
    );

    let out = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("{}: {e}", tr("Falha ao importar o save", "Failed to import the save")))?;

    if out.status.success() {
        let n = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok(format!("{} {n}", tr("Pastas de save importadas:", "Save folders imported:")))
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() { tr("Falha ao importar o save.", "Failed to import the save.") } else { err })
    }
}

pub fn open_in_explorer(path: &Path) {
    let _ = Command::new("explorer")
        .arg(path)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

fn find_xml_tag(xml: &str, from: usize, to: usize, tag: &str) -> Option<(usize, usize)> {
    let open_a = format!("<{tag}>");
    let open_b = format!("<{tag} ");
    let hay = &xml[from..to];
    let start = [hay.find(&open_a), hay.find(&open_b)]
        .into_iter()
        .flatten()
        .min()?
        + from;
    let close = format!("</{tag}>");
    let end = xml[start..to].find(&close)? + start;
    Some((start, end))
}

fn set_xml_value(xml: &mut String, path: &str, value: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    if parts.is_empty() {
        return false;
    }
    let (mut from, mut to) = (0, xml.len());
    for part in &parts[..parts.len() - 1] {
        match find_xml_tag(xml, from, to, part) {
            Some((s, e)) => {
                from = s;
                to = e;
            }
            None => return false,
        }
    }
    let leaf = parts[parts.len() - 1];
    let pattern = format!("<{leaf} value=\"");
    let Some(at) = xml[from..to].find(&pattern) else {
        return false;
    };
    let start = from + at + pattern.len();
    let Some(len) = xml[start..to].find('"') else {
        return false;
    };
    xml.replace_range(start..start + len, value);
    true
}

/// Patches existing `data/<title>/storage/settings/settings.xml` files before
/// launch with clean image + GPU-friendly defaults (after the Leila launcher).
/// Keeps a one-time `.xml.original` backup alongside each patched file.
fn apply_game_settings_xml(root: &Path, tier: &TierPlan, s: &LauncherSettings) {
    let data_dir = root.join("data");
    let Ok(entries) = fs::read_dir(&data_dir) else {
        return;
    };
    let (ui_w, ui_h) = match s.resolution.as_str() {
        "1440p" => ("2560", "1440"),
        _ => ("1920", "1080"),
    };
    let rcas_active = tier.env.contains_key("VICTORY_FSR_SHARP");
    let rt_on = s.ray_tracing == "Software";
    let updates: &[(&str, &str)] = &[
        ("video/uiResolution/width", ui_w),
        ("video/uiResolution/height", ui_h),
        ("graphics/hdr", "false"),
        ("graphics/anisotropicFiltering", "4"),
        ("advancedGraphics/rtDynamicShadows", if rt_on { "true" } else { "false" }),
        ("advancedGraphics/motionBlur", "false"),
        ("advancedGraphics/motionBlurScale", "0.000000"),
        ("advancedGraphics/treeTessellationEnabled", "false"),
        ("advancedGraphics/volumetricsRaymarchResolutionUnclamped", "false"),
        ("advancedGraphics/shadowLongShadows", "false"),
        ("advancedGraphics/shadowParticleShadows", "false"),
        ("advancedGraphics/shadowAlphaTintedShadows", "false"),
        ("advancedGraphics/ssroSampleCount", "1"),
        ("advancedGraphics/waterReflectionResX", "512"),
        ("advancedGraphics/waterReflectionResY", "256"),
        ("advancedGraphics/waterReflectionSSR", "false"),
        ("advancedGraphics/grassLod", "0.450000"),
        ("advancedGraphics/decorationResolutionShift", "2"),
        ("advancedGraphics/lodScale", "0.600000"),
        ("advancedGraphics/smallCullThreshold", "2.200000"),
        ("advancedGraphics/vehicleLodBias", "0.750000"),
        ("advancedGraphics/maxTexUpgradesPerFrame", "3"),
        ("advancedGraphics/texLodScale_Global", "1.250000"),
        ("advancedGraphics/manualMipBias", "-0.500000"),
        // Avoid double-sharpening jagged edges when FSR 3 RCAS is already active.
        ("advancedGraphics/sharpenEnabled", if rcas_active { "false" } else { "true" }),
        ("advancedGraphics/sharpenIntensity", if rcas_active { "0.000000" } else { "0.350000" }),
    ];

    for entry in entries.flatten() {
        let file = entry
            .path()
            .join("storage")
            .join("settings")
            .join("settings.xml");
        if !file.is_file() {
            continue;
        }
        let Ok(mut xml) = fs::read_to_string(&file) else {
            continue;
        };
        let backup = file.with_extension("xml.original");
        if !backup.exists() {
            let _ = fs::write(&backup, &xml);
        }
        let mut changed = 0usize;
        for (path, val) in updates {
            if set_xml_value(&mut xml, path, val) {
                changed += 1;
            }
        }
        if changed > 0 {
            let _ = fs::write(&file, xml);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_nested_settings_xml() {
        let mut xml = String::from(
            "<root><video><uiResolution><width value=\"3840\" /><height value=\"2160\" /></uiResolution></video><advancedGraphics><rtDynamicShadows value=\"true\" /><ssroSampleCount value=\"2\" /></advancedGraphics></root>",
        );
        assert!(set_xml_value(&mut xml, "video/uiResolution/width", "1920"));
        assert!(set_xml_value(&mut xml, "video/uiResolution/height", "1080"));
        assert!(set_xml_value(&mut xml, "advancedGraphics/rtDynamicShadows", "false"));
        assert!(set_xml_value(&mut xml, "advancedGraphics/ssroSampleCount", "1"));
        assert!(!set_xml_value(&mut xml, "advancedGraphics/nonexistent", "0"));
        assert!(xml.contains("<width value=\"1920\" />"));
        assert!(xml.contains("<rtDynamicShadows value=\"false\" />"));
        assert!(xml.contains("<ssroSampleCount value=\"1\" />"));
    }
}
