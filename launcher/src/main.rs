#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod hardware;
mod lang;
mod runner;
mod telemetry;
mod updater;

use config::{
    CardTier, LauncherSettings, build_tier_plan, catalog, detect_runtime_root, inspect_paths, load_settings,
    recommended_preset, save_settings,
};
use lang::tr;
use hardware::{clean_stale_amd_hkids, detect_hardware, inspect_amd_hkids, running_victory_pids};
use runner::{
    TaskProgress, import_save_zip, kill_running_game, launch_game_only, open_in_explorer,
    reset_shader_cache, run_shader_prep,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::WindowExtWindows;
use tao::window::WindowBuilder;
use telemetry::load_telemetry;
use wry::WebContext;
use wry::WebViewBuilder;
use wry::http::{Response, header::CONTENT_TYPE};

const INDEX_HTML: &str = include_str!("../ui/index.html");
const STYLES_CSS: &str = include_str!("../ui/styles.css");
const APP_JS: &str = include_str!("../ui/app.js");
const I18N_JSON: &str = include_str!("../ui/i18n.json");

#[derive(Debug)]
enum UserEvent {
    EvalJs(String),
    WindowCmd(WindowAction),
}

#[derive(Debug)]
enum WindowAction {
    Minimize,
    ToggleMaximize,
    Close,
    Drag,
}

#[derive(Debug, Deserialize)]
struct IpcRequest {
    id: u64,
    cmd: String,
    #[serde(default)]
    payload: Value,
}

#[derive(Debug, Serialize)]
struct IpcResponse {
    id: u64,
    ok: bool,
    data: Value,
    error: Option<String>,
}

struct AppState {
    runtime_root: PathBuf,
    hw: hardware::HardwareInfo,
    settings: Mutex<LauncherSettings>,
    prep_cancel: Arc<AtomicBool>,
    prep_running: Arc<AtomicBool>,
    release: Mutex<Option<updater::ReleaseInfo>>,
    updating: AtomicBool,
}

fn main() {
    let runtime_root = detect_runtime_root();
    let hw = detect_hardware();
    // Auto-clean stale AMD HKIDs so Snipping Tool never freezes; off the
    // startup path, as it lists every process twice.
    std::thread::spawn(|| {
        let _ = clean_stale_amd_hkids(false);
    });
    let mut settings = load_settings(&runtime_root);
    // First run: start from the profile recommended for this PC.
    if !runtime_root.join("victory.ini").exists() {
        settings = recommended_preset(&settings, &hw);
    }

    let state = Arc::new(AppState {
        runtime_root,
        hw,
        settings: Mutex::new(settings),
        prep_cancel: Arc::new(AtomicBool::new(false)),
        prep_running: Arc::new(AtomicBool::new(false)),
        release: Mutex::new(None),
        updating: AtomicBool::new(false),
    });

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("Victory Dub")
        .with_inner_size(LogicalSize::new(1240.0, 770.0))
        .with_min_inner_size(LogicalSize::new(1020.0, 660.0))
        .with_decorations(false)
        .with_resizable(true)
        .build(&event_loop)
        .expect("failed to create launcher window");

    // Center window on primary monitor
    if let Some(monitor) = window.current_monitor() {
        let mon_size = monitor.size();
        let win_size = window.outer_size();
        let x = (mon_size.width.saturating_sub(win_size.width)) / 2;
        let y = (mon_size.height.saturating_sub(win_size.height)) / 2;
        window.set_outer_position(PhysicalPosition::new(x as i32, y as i32));
    }

    // Native Windows 11 rounded corners + dark border frame
    apply_win11_dwm(window.hwnd() as isize);

    let ipc_proxy = proxy.clone();
    let ipc_state = state.clone();

    let webview_data_dir = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("VictoryDubLauncher")
        .join("WebView2");
    let mut web_context = WebContext::new(Some(webview_data_dir));

    let webview = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_background_color((13, 16, 21, 255))
        .with_custom_protocol("app".into(), |_id, request| {
            let path = request.uri().path();
            let (mime, body): (&str, &[u8]) = match path {
                "/styles.css" => ("text/css; charset=utf-8", STYLES_CSS.as_bytes()),
                "/app.js" => ("application/javascript; charset=utf-8", APP_JS.as_bytes()),
                "/i18n.json" => ("application/json; charset=utf-8", I18N_JSON.as_bytes()),
                _ => ("text/html; charset=utf-8", INDEX_HTML.as_bytes()),
            };
            Response::builder()
                .header(CONTENT_TYPE, mime)
                .body(body.to_vec().into())
                .unwrap()
        })
        .with_url("http://app.localhost/")
        .with_ipc_handler(move |req| {
            let body = req.body().to_string();
            let Ok(parsed) = serde_json::from_str::<IpcRequest>(&body) else {
                return;
            };
            let proxy_c = ipc_proxy.clone();
            let state_c = ipc_state.clone();

            // Window controls must run on the UI event loop immediately
            match parsed.cmd.as_str() {
                "win_minimize" => {
                    let _ = proxy_c.send_event(UserEvent::WindowCmd(WindowAction::Minimize));
                    send_ipc_ok(&proxy_c, parsed.id, json!(true));
                    return;
                }
                "win_maximize" => {
                    let _ = proxy_c.send_event(UserEvent::WindowCmd(WindowAction::ToggleMaximize));
                    send_ipc_ok(&proxy_c, parsed.id, json!(true));
                    return;
                }
                "win_close" => {
                    let _ = proxy_c.send_event(UserEvent::WindowCmd(WindowAction::Close));
                    send_ipc_ok(&proxy_c, parsed.id, json!(true));
                    return;
                }
                "win_drag" => {
                    let _ = proxy_c.send_event(UserEvent::WindowCmd(WindowAction::Drag));
                    send_ipc_ok(&proxy_c, parsed.id, json!(true));
                    return;
                }
                _ => {}
            }

            std::thread::spawn(move || {
                handle_ipc_command(parsed, state_c, proxy_c);
            });
        })
        .build(&window)
        .expect("failed to build WebView2");

    // Background watcher: notifies UI whenever victory.exe starts/stops and refreshes HKIDs/telemetry
    let poll_proxy = proxy.clone();
    let poll_state = state.clone();
    std::thread::spawn(move || {
        let mut last_running = !running_victory_pids().is_empty();
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let now_running = !running_victory_pids().is_empty();
            if now_running != last_running {
                last_running = now_running;
                if !now_running {
                    // Game exited: auto-clean HKIDs and push fresh telemetry!
                    let hkid = clean_stale_amd_hkids(false);
                    let tel = load_telemetry(&poll_state.runtime_root);
                    send_event(
                        &poll_proxy,
                        "game_state",
                        json!({
                            "running": false,
                            "hkids": hkid,
                            "telemetry": tel
                        }),
                    );
                } else {
                    send_event(&poll_proxy, "game_state", json!({ "running": true }));
                }
            }
        }
    });

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {}
            Event::UserEvent(UserEvent::EvalJs(script)) => {
                let _ = webview.evaluate_script(&script);
            }
            Event::UserEvent(UserEvent::WindowCmd(act)) => match act {
                WindowAction::Minimize => window.set_minimized(true),
                WindowAction::ToggleMaximize => window.set_maximized(!window.is_maximized()),
                WindowAction::Close => *control_flow = ControlFlow::Exit,
                WindowAction::Drag => {
                    let _ = window.drag_window();
                }
            },
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *control_flow = ControlFlow::Exit,
            _ => {}
        }
    });
}

fn apply_win11_dwm(hwnd: isize) {
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: u32 = 2;
    let dark: i32 = 1;
    let round: u32 = DWMWCP_ROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd as _,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd as _,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &round as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

fn handle_ipc_command(req: IpcRequest, state: Arc<AppState>, proxy: EventLoopProxy<UserEvent>) {
    let id = req.id;
    let result = dispatch_ipc_command(req, state, &proxy);
    match result {
        Ok(data) => send_ipc_ok(&proxy, id, data),
        Err(err) => send_ipc_err(&proxy, id, err),
    }
}

fn dispatch_ipc_command(
    req: IpcRequest,
    state: Arc<AppState>,
    proxy: &EventLoopProxy<UserEvent>,
) -> Result<Value, String> {
    match req.cmd.as_str() {
        "get_state" => {
            let s = state.settings.lock().unwrap().clone();
            let paths = inspect_paths(&state.runtime_root, &s);
            let tier = build_tier_plan(&state.runtime_root, &state.hw, &s);
            let telemetry = load_telemetry(&state.runtime_root);
            let hkids = inspect_amd_hkids();
            let game_running = !running_victory_pids().is_empty();
            let prep_running = state.prep_running.load(Ordering::Relaxed);
            Ok(json!({
                "hardware": state.hw,
                "catalog": catalog(),
                "recommended": recommended_preset(&s, &state.hw),
                "cardTier": CardTier::of(&state.hw),
                "recommendedMeasured": CardTier::of(&state.hw).measured(),
                "settings": s,
                "paths": paths,
                "tier": tier,
                "telemetry": telemetry,
                "hkids": hkids,
                "gameRunning": game_running,
                "prepRunning": prep_running,
                "version": format!("v{}", updater::CURRENT)
            }))
        }
        "save_settings" => {
            match serde_json::from_value::<LauncherSettings>(req.payload) {
                Ok(new_s) => {
                    save_settings(&state.runtime_root, &new_s)?;
                    *state.settings.lock().unwrap() = new_s.clone();
                    let paths = inspect_paths(&state.runtime_root, &new_s);
                    let tier = build_tier_plan(&state.runtime_root, &state.hw, &new_s);
                    Ok(json!({ "settings": new_s, "paths": paths, "tier": tier }))
                }
                Err(e) => Err(format!("{}: {e}", tr("Configuração inválida", "Invalid settings"))),
            }
        }
        "apply_recommended" => {
            let cur = state.settings.lock().unwrap().clone();
            let rec = recommended_preset(&cur, &state.hw);
            save_settings(&state.runtime_root, &rec)?;
            *state.settings.lock().unwrap() = rec.clone();
            let paths = inspect_paths(&state.runtime_root, &rec);
            let tier = build_tier_plan(&state.runtime_root, &state.hw, &rec);
            Ok(json!({ "settings": rec, "paths": paths, "tier": tier }))
        }
        "set_language" => {
            let en = req.payload.get("lang").and_then(|v| v.as_str()) == Some("en");
            lang::set_english(en);
            Ok(json!(true))
        }
        "launch" => {
            if state.prep_running.load(Ordering::Relaxed) {
                Err(tr("Os shaders já estão sendo aquecidos.", "Shaders are already being warmed."))
            } else {
                let s = state.settings.lock().unwrap().clone();
                let _ = save_settings(&state.runtime_root, &s);
                if s.precompile != "Off" {
                    state.prep_running.store(true, Ordering::Relaxed);
                    state.prep_cancel.store(false, Ordering::Relaxed);
                    let proxy_bg = proxy.clone();
                    let state_bg = state.clone();
                    std::thread::spawn(move || {
                        let prep_res = run_shader_prep(
                            &state_bg.runtime_root,
                            &state_bg.hw,
                            &s,
                            state_bg.prep_cancel.clone(),
                            |prog| send_event(&proxy_bg, "prep_progress", json!(prog)),
                        );
                        state_bg.prep_running.store(false, Ordering::Relaxed);
                        match prep_res {
                            Ok(()) => {
                                match launch_game_only(&state_bg.runtime_root, &state_bg.hw, &s) {
                                    Ok(msg) => {
                                        send_event(&proxy_bg, "game_state", json!({ "running": true }));
                                        send_event(&proxy_bg, "toast", json!({ "kind": "ok", "message": msg }));
                                    }
                                    Err(err) => {
                                        send_event(&proxy_bg, "toast", json!({ "kind": "err", "message": err }));
                                    }
                                }
                            }
                            Err(err) => {
                                send_event(
                                    &proxy_bg,
                                    "prep_progress",
                                    json!(TaskProgress {
                                        active: false,
                                        phase: tr("Interrompido", "Stopped"),
                                        step: 0,
                                        total_steps: 2,
                                        percent: 0.0,
                                        detail: err.clone(),
                                        log_line: err.clone(),
                                        done: false,
                                        error: Some(err.clone()),
                                    }),
                                );
                                send_event(&proxy_bg, "toast", json!({ "kind": "err", "message": err }));
                            }
                        }
                    });
                    Ok(json!({ "startedPrep": true }))
                } else {
                    let msg = launch_game_only(&state.runtime_root, &state.hw, &s)?;
                    send_event(&proxy, "game_state", json!({ "running": true }));
                    Ok(json!({ "startedPrep": false, "message": msg }))
                }
            }
        }
        "warm_shaders" => {
            if state.prep_running.load(Ordering::Relaxed) {
                Err(tr("Os shaders já estão sendo aquecidos.", "Shaders are already being warmed."))
            } else {
                let s = state.settings.lock().unwrap().clone();
                let _ = save_settings(&state.runtime_root, &s);
                state.prep_running.store(true, Ordering::Relaxed);
                state.prep_cancel.store(false, Ordering::Relaxed);
                let proxy_bg = proxy.clone();
                let state_bg = state.clone();
                std::thread::spawn(move || {
                    let res = run_shader_prep(
                        &state_bg.runtime_root,
                        &state_bg.hw,
                        &s,
                        state_bg.prep_cancel.clone(),
                        |prog| send_event(&proxy_bg, "prep_progress", json!(prog)),
                    );
                    state_bg.prep_running.store(false, Ordering::Relaxed);
                    let hkids = inspect_amd_hkids();
                    let paths = inspect_paths(&state_bg.runtime_root, &s);
                    send_event(&proxy_bg, "hkids_update", json!({ "hkids": hkids, "paths": paths }));
                    if let Err(err) = res {
                        send_event(&proxy_bg, "toast", json!({ "kind": "err", "message": err }));
                    } else {
                        send_event(&proxy_bg, "toast", json!({ "kind": "ok", "message": tr("Shaders aquecidos.", "Shaders warmed.") }));
                    }
                });
                Ok(json!({ "started": true }))
            }
        }
        "cancel_prep" => {
            state.prep_cancel.store(true, Ordering::Relaxed);
            Ok(json!(true))
        }
        "kill_game" => {
            let killed = kill_running_game()?;
            send_event(&proxy, "game_state", json!({ "running": false }));
            Ok(json!({ "killed": killed }))
        }
        "clean_hkids" => {
            let restart_snip = req
                .payload
                .get("restartSnipping")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let status = clean_stale_amd_hkids(restart_snip);
            Ok(json!(status))
        }
        "refresh_telemetry" => {
            let tel = load_telemetry(&state.runtime_root);
            let hkids = inspect_amd_hkids();
            let s = state.settings.lock().unwrap().clone();
            let paths = inspect_paths(&state.runtime_root, &s);
            Ok(json!({ "telemetry": tel, "hkids": hkids, "paths": paths }))
        }
        "pick_game_dir" => {
            let picked = rfd::FileDialog::new()
                .set_title(tr("Selecione a pasta do jogo", "Pick the game folder"))
                .pick_folder();
            if let Some(folder) = picked {
                let mut s = state.settings.lock().unwrap().clone();
                s.game_dir = folder.to_string_lossy().to_string();
                save_settings(&state.runtime_root, &s)?;
                *state.settings.lock().unwrap() = s.clone();
                let paths = inspect_paths(&state.runtime_root, &s);
                let tier = build_tier_plan(&state.runtime_root, &state.hw, &s);
                Ok(json!({ "picked": true, "settings": s, "paths": paths, "tier": tier }))
            } else {
                Ok(json!({ "picked": false }))
            }
        }
        "import_save" => {
            let picked = rfd::FileDialog::new()
                .set_title(tr("Selecione um save (.zip)", "Pick a save (.zip)"))
                .add_filter("Save ZIP", &["zip"])
                .pick_file();
            if let Some(file) = picked {
                let msg = import_save_zip(&state.runtime_root, &file)?;
                Ok(json!({ "imported": true, "message": msg }))
            } else {
                Ok(json!({ "imported": false }))
            }
        }
        "reset_shaders" => {
            let msg = reset_shader_cache(&state.runtime_root)?;
            let s = state.settings.lock().unwrap().clone();
            let paths = inspect_paths(&state.runtime_root, &s);
            Ok(json!({ "message": msg, "paths": paths }))
        }
        "check_update" => {
            let info = updater::check_latest()?;
            *state.release.lock().unwrap() = Some(info.clone());
            Ok(json!(info))
        }
        "install_update" => {
            if !running_victory_pids().is_empty() {
                return Err(tr("Feche o jogo antes de atualizar.", "Close the game before updating."));
            }
            if state.prep_running.load(Ordering::Relaxed) {
                return Err(tr("Espere o aquecimento de shaders terminar.", "Wait for the shader warm-up to finish."));
            }
            let Some(info) = state.release.lock().unwrap().clone() else {
                return Err(tr("Procure a atualização primeiro.", "Check for the update first."));
            };
            if state.updating.swap(true, Ordering::SeqCst) {
                return Err(tr("A atualização já está em andamento.", "The update is already running."));
            }
            let proxy_bg = proxy.clone();
            let state_bg = state.clone();
            std::thread::spawn(move || {
                let res = updater::install(&state_bg.runtime_root, &info, |p| {
                    send_event(&proxy_bg, "update_progress", json!(p))
                });
                match res {
                    Ok(tag) => {
                        send_event(&proxy_bg, "update_done", json!({ "tag": tag }));
                        std::thread::sleep(Duration::from_millis(1500));
                        updater::restart(&state_bg.runtime_root);
                        let _ = proxy_bg.send_event(UserEvent::WindowCmd(WindowAction::Close));
                    }
                    Err(err) => {
                        state_bg.updating.store(false, Ordering::SeqCst);
                        send_event(&proxy_bg, "update_failed", json!({ "message": err }));
                    }
                }
            });
            Ok(json!({ "started": true }))
        }
        "open_release_page" => {
            let page = state
                .release
                .lock()
                .unwrap()
                .as_ref()
                .map(|r| r.page.clone())
                .unwrap_or_else(|| "https://github.com/JeffeSouza/victory_dub/releases".into());
            if page.starts_with("https://github.com/") {
                open_in_explorer(std::path::Path::new(&page));
            }
            Ok(json!(true))
        }
        "open_folder" => {
            let target = req.payload.get("target").and_then(|v| v.as_str()).unwrap_or("root");
            let p = match target {
                "logs" => state.runtime_root.join("logs"),
                "saves" => state.runtime_root.join("data"),
                "ini" => state.runtime_root.join("victory.ini"),
                _ => state.runtime_root.clone(),
            };
            open_in_explorer(&p);
            Ok(json!(true))
        }
        other => Err(format!("{}: {other}", tr("Comando desconhecido", "Unknown command"))),
    }
}

fn send_ipc_ok(proxy: &EventLoopProxy<UserEvent>, id: u64, data: Value) {
    let resp = IpcResponse {
        id,
        ok: true,
        data,
        error: None,
    };
    if let Ok(json_str) = serde_json::to_string(&resp) {
        let js = format!("window.__onIpcResponse && window.__onIpcResponse({json_str});");
        let _ = proxy.send_event(UserEvent::EvalJs(js));
    }
}

fn send_ipc_err(proxy: &EventLoopProxy<UserEvent>, id: u64, error: String) {
    let resp = IpcResponse {
        id,
        ok: false,
        data: Value::Null,
        error: Some(error),
    };
    if let Ok(json_str) = serde_json::to_string(&resp) {
        let js = format!("window.__onIpcResponse && window.__onIpcResponse({json_str});");
        let _ = proxy.send_event(UserEvent::EvalJs(js));
    }
}

fn send_event(proxy: &EventLoopProxy<UserEvent>, kind: &str, payload: Value) {
    let evt = json!({ "kind": kind, "payload": payload });
    if let Ok(json_str) = serde_json::to_string(&evt) {
        let js = format!("window.__onBackendEvent && window.__onBackendEvent({json_str});");
        let _ = proxy.send_event(UserEvent::EvalJs(js));
    }
}
