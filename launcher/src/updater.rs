//! Updates from the fork's GitHub releases: the latest release's zip is
//! downloaded, checked against its SHA-256 and unpacked over the install.
//!
//! Only the files the release ships are replaced (the runtime, the launcher,
//! `fidelityfx\`, `D3D12\`, `LICENSE`, `README.md`); `victory.ini`, `data\`,
//! `cache\` and `logs\` are never touched. Every replaced file is moved first
//! to `update\backup-v<old>\`, so one folder holds the way back. The running
//! launcher cannot be overwritten, but Windows lets it be renamed, so it is
//! moved to the backup like the others and the new one is started after.

use crate::lang::tr;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const LATEST_URL: &str = "https://api.github.com/repos/JeffeSouza/victory_dub/releases/latest";
const RELEASES_PAGE: &str = "https://github.com/JeffeSouza/victory_dub/releases";
const USER_AGENT: &str = "VictoryDubLauncher";
/// The bundle this launcher came in; bump it with every release tag.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
pub const LAUNCHER_NAME: &str = "Victory-Dub-Launcher.exe";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseInfo {
    pub current: String,
    pub latest: String,
    pub newer: bool,
    pub name: String,
    pub notes: String,
    pub page: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub phase: String,
    pub percent: f64,
    pub detail: String,
}

/// `v1.2.3` or `1.2.3` -> `(1, 2, 3)`; missing parts are 0.
pub fn parse_version(tag: &str) -> Option<(u32, u32, u32)> {
    let t = tag.trim().trim_start_matches(['v', 'V']);
    let core = t.split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u32>());
    let major = parts.next()?.ok()?;
    let minor = parts.next().unwrap_or(Ok(0)).ok()?;
    let patch = parts.next().unwrap_or(Ok(0)).ok()?;
    Some((major, minor, patch))
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// The SHA-256 the release states: the asset's `digest` from the API, else
/// the 64-hex code the notes give after "SHA-256".
fn release_sha(asset: &serde_json::Value, notes: &str) -> String {
    if let Some(d) = asset.get("digest").and_then(|v| v.as_str())
        && let Some(hex) = d.strip_prefix("sha256:")
        && is_sha_hex(hex)
    {
        return hex.to_ascii_lowercase();
    }
    let lower = notes.to_ascii_lowercase();
    if let Some(at) = lower.find("sha-256") {
        let tail = &lower[at..];
        let mut run = String::new();
        for c in tail.chars() {
            if c.is_ascii_hexdigit() {
                run.push(c);
                if run.len() == 64 {
                    return run;
                }
            } else {
                run.clear();
            }
        }
    }
    String::new()
}

fn is_sha_hex(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn agent(global: Option<Duration>) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(global)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .build()
        .into()
}

pub fn check_latest() -> Result<ReleaseInfo, String> {
    let offline = || tr("Não foi possível consultar o GitHub", "Could not reach GitHub");
    let mut resp = agent(Some(Duration::from_secs(20)))
        .get(LATEST_URL)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("{}: {e}", offline()))?;
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("{}: {e}", offline()))?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", offline()))?;

    let latest = v.get("tag_name").and_then(|t| t.as_str()).unwrap_or("").to_string();
    let notes = v.get("body").and_then(|t| t.as_str()).unwrap_or("").to_string();
    let asset = v
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|a| {
            a.iter().find(|x| {
                x.get("name")
                    .and_then(|n| n.as_str())
                    .is_some_and(|n| n.to_ascii_lowercase().ends_with(".zip"))
            })
        })
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let str_of = |k: &str| asset.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();

    Ok(ReleaseInfo {
        current: format!("v{CURRENT}"),
        newer: is_newer(&latest, CURRENT),
        name: v.get("name").and_then(|t| t.as_str()).unwrap_or(&latest).to_string(),
        page: v
            .get("html_url")
            .and_then(|t| t.as_str())
            .unwrap_or(RELEASES_PAGE)
            .to_string(),
        asset_name: str_of("name"),
        asset_url: str_of("browser_download_url"),
        asset_size: asset.get("size").and_then(|x| x.as_u64()).unwrap_or(0),
        sha256: release_sha(&asset, &notes),
        latest,
        notes,
    })
}

/// Where a zip entry goes in the install, or `None` for a file the update
/// does not replace. A single top folder in the zip is dropped.
fn install_path(name: &Path, top: Option<&str>) -> Option<PathBuf> {
    let mut parts: Vec<String> = name
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    if let Some(top) = top
        && parts.first().map(String::as_str) == Some(top)
    {
        parts.remove(0);
    }
    let first = parts.first()?.to_ascii_lowercase();
    let ok = match parts.len() {
        1 => matches!(
            first.as_str(),
            "victory.exe" | "victory-dub-launcher.exe" | "license" | "readme.md"
        ),
        _ => first == "fidelityfx" || first == "d3d12",
    };
    ok.then(|| parts.iter().collect())
}

/// The single folder every entry sits in, if there is one.
fn common_top(names: &[PathBuf]) -> Option<String> {
    let mut top: Option<String> = None;
    for n in names {
        let mut comps = n.components();
        let first = comps.next()?.as_os_str().to_string_lossy().to_string();
        comps.next()?;
        match &top {
            None => top = Some(first),
            Some(t) if *t == first => {}
            Some(_) => return None,
        }
    }
    top
}

/// Downloads, checks and installs `rel` into `root`. Returns the tag
/// installed; the caller restarts the launcher.
pub fn install(root: &Path, rel: &ReleaseInfo, progress: impl Fn(UpdateProgress)) -> Result<String, String> {
    if !rel.newer {
        return Err(tr("Já está na versão mais nova.", "Already on the newest version."));
    }
    if rel.asset_url.is_empty() {
        return Err(tr("A release não tem um zip.", "The release has no zip."));
    }
    if !is_sha_hex(&rel.sha256) {
        return Err(tr(
            "A release não informa o SHA-256 do zip; atualize pela página de releases.",
            "The release gives no SHA-256 for its zip; update from the releases page.",
        ));
    }
    if !root.join("victory.exe").exists() {
        return Err(tr(
            "O launcher não está numa pasta do Victory Dub (falta o victory.exe).",
            "The launcher is not in a Victory Dub folder (victory.exe is missing).",
        ));
    }

    let work = root.join("update");
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let zip_path = work.join(if rel.asset_name.is_empty() { "release.zip" } else { &rel.asset_name });
    let part = zip_path.with_extension("zip.part");

    // 1. Download, hashing as it arrives.
    let phase_dl = tr("Baixando", "Downloading");
    let resp = agent(None)
        .get(&rel.asset_url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("{}: {e}", tr("Falha no download", "Download failed")))?;
    let total = resp.body().content_length().unwrap_or(rel.asset_size).max(1);
    let mut reader = resp.into_body().into_with_config().limit(u64::MAX).reader();
    let mut out = File::create(&part).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut got: u64 = 0;
    let mut last_pct = -1i64;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("{}: {e}", tr("Falha no download", "Download failed")))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        let pct = (got * 100 / total) as i64;
        if pct != last_pct {
            last_pct = pct;
            progress(UpdateProgress {
                phase: phase_dl.clone(),
                percent: pct.min(100) as f64 * 0.9,
                detail: format!("{:.1} / {:.1} MB", got as f64 / 1048576.0, total as f64 / 1048576.0),
            });
        }
    }
    drop(out);

    // 2. Check.
    let sum: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if sum != rel.sha256 {
        let _ = fs::remove_file(&part);
        return Err(tr(
            "O SHA-256 do zip baixado não confere; nada foi alterado.",
            "The downloaded zip's SHA-256 does not match; nothing was changed.",
        ));
    }
    let _ = fs::remove_file(&zip_path);
    fs::rename(&part, &zip_path).map_err(|e| e.to_string())?;

    // 3. Unpack the files the update replaces into a staging folder.
    progress(UpdateProgress {
        phase: tr("Extraindo", "Extracting"),
        percent: 92.0,
        detail: rel.asset_name.clone(),
    });
    let staging = work.join(format!("new-{}", rel.latest));
    let _ = fs::remove_dir_all(&staging);
    let file = File::open(&zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let names: Vec<PathBuf> = (0..archive.len())
        .filter_map(|i| archive.by_index(i).ok().filter(|e| !e.is_dir()).and_then(|e| e.enclosed_name()))
        .collect();
    let top = common_top(&names);
    let mut staged: Vec<PathBuf> = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let Some(name) = entry.enclosed_name() else { continue };
        let Some(rel_path) = install_path(&name, top.as_deref()) else { continue };
        let dest = staging.join(&rel_path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut f = File::create(&dest).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut f).map_err(|e| e.to_string())?;
        staged.push(rel_path);
    }
    if !staged.iter().any(|p| p.as_os_str().eq_ignore_ascii_case("victory.exe")) {
        let _ = fs::remove_dir_all(&staging);
        return Err(tr("O zip da release não tem o victory.exe.", "The release zip has no victory.exe."));
    }

    // 4. Swap: each current file to the backup, the new one in its place.
    progress(UpdateProgress {
        phase: tr("Instalando", "Installing"),
        percent: 96.0,
        detail: String::new(),
    });
    let backup = work.join(format!("backup-v{CURRENT}"));
    let _ = fs::remove_dir_all(&backup);
    let mut done: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let swap = |rel_path: &PathBuf, done: &mut Vec<(PathBuf, Option<PathBuf>)>| -> Result<(), String> {
        let dest = root.join(rel_path);
        let mut saved = None;
        if dest.exists() {
            let b = backup.join(rel_path);
            if let Some(parent) = b.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::rename(&dest, &b).map_err(|e| format!("{}: {e}", dest.display()))?;
            saved = Some(b);
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        done.push((dest.clone(), saved));
        fs::rename(staging.join(rel_path), &dest).map_err(|e| format!("{}: {e}", dest.display()))
    };
    for rel_path in &staged {
        if let Err(err) = swap(rel_path, &mut done) {
            // Put back what was moved, newest first.
            for (dest, saved) in done.iter().rev() {
                let _ = fs::remove_file(dest);
                if let Some(b) = saved {
                    let _ = fs::rename(b, dest);
                }
            }
            let _ = fs::remove_dir_all(&staging);
            return Err(format!(
                "{} {err}",
                tr("A instalação falhou e foi desfeita:", "The install failed and was undone:")
            ));
        }
    }
    let _ = fs::remove_dir_all(&staging);
    let _ = fs::remove_file(&zip_path);
    progress(UpdateProgress {
        phase: tr("Pronto", "Done"),
        percent: 100.0,
        detail: rel.latest.clone(),
    });
    Ok(rel.latest.clone())
}

/// Starts the launcher the update installed (else the running one) and
/// returns; the caller exits.
pub fn restart(root: &Path) {
    let fresh = root.join(LAUNCHER_NAME);
    let exe = if fresh.exists() {
        fresh
    } else {
        match std::env::current_exe() {
            Ok(p) => p,
            Err(_) => return,
        }
    };
    let _ = std::process::Command::new(exe).current_dir(root).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare() {
        assert_eq!(parse_version("v1.0.3"), Some((1, 0, 3)));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("v2.0.0-beta"), Some((2, 0, 0)));
        assert!(is_newer("v1.0.10", "1.0.9"));
        assert!(!is_newer("v1.0.3", "1.0.3"));
        assert!(!is_newer("junk", "1.0.3"));
    }

    #[test]
    fn sha_from_digest_or_notes() {
        let hex = "b19383f153e28fb0b7dd8af9856b50998dbe20c5ab759f3750333fbb1dfc8a27";
        let asset = serde_json::json!({ "digest": format!("sha256:{hex}") });
        assert_eq!(release_sha(&asset, ""), hex);
        let notes = format!("Notas\n\nSHA-256 do zip: `{}`\n", hex.to_uppercase());
        assert_eq!(release_sha(&serde_json::Value::Null, &notes), hex);
        assert_eq!(release_sha(&serde_json::Value::Null, "sem hash"), "");
    }

    #[test]
    fn only_shipped_files_are_installed() {
        let names: Vec<PathBuf> = ["Victory-Dub-v1/victory.exe", "Victory-Dub-v1/D3D12/D3D12Core.dll"]
            .iter()
            .map(PathBuf::from)
            .collect();
        let top = common_top(&names);
        assert_eq!(top.as_deref(), Some("Victory-Dub-v1"));
        assert_eq!(
            install_path(Path::new("Victory-Dub-v1/victory.exe"), top.as_deref()),
            Some(PathBuf::from("victory.exe"))
        );
        assert_eq!(
            install_path(Path::new("fidelityfx/a.dll"), None),
            Some(PathBuf::from("fidelityfx").join("a.dll"))
        );
        assert_eq!(install_path(Path::new("victory.ini"), None), None);
        assert_eq!(install_path(Path::new("data/save.bin"), None), None);
        assert_eq!(common_top(&[PathBuf::from("victory.exe")]), None);
    }

    /// Talks to GitHub and installs the real latest release into a scratch
    /// folder: `cargo test -- --ignored live_` with VICTORY_UPDATE_TEST_DIR set.
    #[test]
    #[ignore]
    fn live_check_and_install() {
        let mut rel = check_latest().expect("check");
        assert!(rel.latest.starts_with('v'), "{rel:?}");
        assert!(is_sha_hex(&rel.sha256), "{rel:?}");
        let root = PathBuf::from(std::env::var("VICTORY_UPDATE_TEST_DIR").expect("dir"));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("victory.exe"), b"old").unwrap();
        fs::write(root.join("victory.ini"), b"keep").unwrap();
        rel.newer = true;
        let tag = install(&root, &rel, |p| eprintln!("{} {:.0}% {}", p.phase, p.percent, p.detail)).expect("install");
        assert_eq!(tag, rel.latest);
        assert!(fs::metadata(root.join("victory.exe")).unwrap().len() > 1000);
        assert_eq!(fs::read(root.join("victory.ini")).unwrap(), b"keep");
        assert_eq!(fs::read(root.join("update").join(format!("backup-v{CURRENT}")).join("victory.exe")).unwrap(), b"old");
    }
}
