use crate::action::execute_action;
use crate::cli::OpenRequest;
use crate::config::{
    load, FrontendPayload, LoadedConfig, Position, DEFAULT_WINDOW_SIZE,
};
use crate::platform::{self, WindowPlatform};
use crate::{log_debug, log_error, log_info, log_warn};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunMode {
    /// A single standalone invocation: exits after the wheel is dismissed.
    Standalone,
    /// Keeps a hidden pre-created window and serves later `rotary open` calls.
    Daemon,
}

#[derive(Debug, Clone, Copy, Default)]
struct CurrentFlags {
    dry_run: bool,
}

pub struct AppState {
    mode: RunMode,
    config_path: PathBuf,
    cache: Mutex<Option<LoadedConfig>>,
    pending: Mutex<Option<OpenRequest>>,
    frontend_ready: AtomicBool,
    current_flags: Mutex<CurrentFlags>,
    platform: Mutex<Option<WindowPlatform>>,
}

pub fn run(
    mode: RunMode,
    config_path: PathBuf,
    initial_request: Option<OpenRequest>,
    enable_single_instance: bool,
) -> anyhow::Result<()> {
    let state = AppState {
        mode,
        config_path,
        cache: Mutex::new(None),
        pending: Mutex::new(if mode == RunMode::Standalone {
            initial_request
        } else {
            None
        }),
        frontend_ready: AtomicBool::new(false),
        current_flags: Mutex::new(CurrentFlags::default()),
        platform: Mutex::new(None),
    };

    let mut builder = tauri::Builder::default();
    if enable_single_instance {
        builder = builder.plugin(tauri_plugin_single_instance::init(
            |app, argv, cwd| {
                handle_second_instance(app, argv, cwd);
            },
        ));
    }

    #[cfg(feature = "global-shortcut")]
    {
        builder = builder.plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        queue_open(app, OpenRequest::default());
                    }
                })
                .build(),
        );
    }

    builder
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            frontend_ready,
            execute_item,
            dismiss
        ])
        .setup(|app| {
            setup_app(app.handle().clone()).map_err(|error| {
                log_error!("setup failed: {error:#}");
                error.to_string()
            })?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .map_err(|error| anyhow::anyhow!("Tauri runtime error: {error}"))?;
    Ok(())
}

fn setup_app(app: AppHandle) -> anyhow::Result<()> {
    let state = app.state::<AppState>();

    // Initial config read is only used for the window size and shortcut setup.
    // Every show re-reads the file (hot reload); a failure here is not fatal.
    let initial_config = match load(&state.config_path) {
        Ok(config) => {
            let size = config.general.window_size as f64;
            *state.cache.lock().expect("cache lock") = Some(config);
            size
        }
        Err(error) => {
            log_error!("initial config load failed: {}", error.to_string().trim());
            DEFAULT_WINDOW_SIZE as f64
        }
    };

    let window = create_window(&app, initial_config)?;
    let platform = platform::init_window(&window);
    *state.platform.lock().expect("platform lock") = Some(platform);

    let close_handle = app.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            let state = close_handle.state::<AppState>();
            if state.mode == RunMode::Daemon {
                api.prevent_close();
                if let Some(window) = close_handle.get_webview_window("main") {
                    let _ = window.hide();
                }
                log_debug!("close requested on daemon window: hiding instead of exiting");
            }
        }
    });

    #[cfg(feature = "global-shortcut")]
    setup_global_shortcut(&app, &state);

    #[cfg(not(feature = "global-shortcut"))]
    if let Some(shortcut) = state
        .cache
        .lock()
        .expect("cache lock")
        .as_ref()
        .and_then(|config| config.general.shortcut.clone())
    {
        log_warn!(
            "general.shortcut = \"{shortcut}\" is configured but this build has no global-shortcut feature; bind an external shortcut to `rotary open` instead"
        );
    }

    log_info!(
        "window created: mode={:?}, platform={platform:?}, config={}",
        state.mode,
        state.config_path.display()
    );
    Ok(())
}

fn create_window(app: &AppHandle, size: f64) -> anyhow::Result<WebviewWindow> {
    let window = WebviewWindowBuilder::new(
        app,
        "main",
        WebviewUrl::App("index.html".into()),
    )
    .title("Rotary")
    .inner_size(size, size)
    .resizable(false)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .visible(false)
    .focused(false)
    .build()?;
    Ok(window)
}

#[cfg(feature = "global-shortcut")]
fn setup_global_shortcut(app: &AppHandle, state: &tauri::State<'_, AppState>) {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;

    let shortcut = state
        .cache
        .lock()
        .expect("cache lock")
        .as_ref()
        .and_then(|config| config.general.shortcut.clone());
    match shortcut {
        Some(shortcut) => match app.global_shortcut().register(shortcut.as_str()) {
            Ok(()) => log_info!("registered global shortcut: {shortcut}"),
            Err(error) => log_error!("cannot register global shortcut '{shortcut}': {error}"),
        },
        None => {}
    }
}

fn handle_second_instance(app: &AppHandle, argv: Vec<String>, cwd: String) {
    match crate::cli::parse_forward_request(&argv) {
        Some(mut request) => {
            if let Some(config) = &request.config {
                let candidate = crate::config::resolve_config_path(Some(config));
                let state = app.state::<AppState>();
                if candidate != state.config_path {
                    log_warn!(
                        "forwarded --config {} is ignored: this running instance uses {}; start a separate instance with `rotary open --no-daemon --config ...`",
                        candidate.display(),
                        state.config_path.display()
                    );
                }
                request.config = None;
            }
            log_info!(
                "forwarded open request from cwd {cwd}: page={:?}, hold={}, no_anim={}, dry_run={}",
                request.page,
                request.hold,
                request.no_anim,
                request.dry_run
            );
            queue_open(app, request);
        }
        None => {
            log_warn!("ignored forwarded invocation (not an open command): {argv:?}");
        }
    }
}

/// Queue a show request. Safe to call from any thread; the actual show runs on
/// the GTK main thread via `run_on_main_thread`.
pub fn queue_open(app: &AppHandle, request: OpenRequest) {
    let state = app.state::<AppState>();
    *state.pending.lock().expect("pending lock") = Some(request);
    if state.frontend_ready.load(Ordering::SeqCst) {
        let handle = app.clone();
        if let Err(error) = app.run_on_main_thread(move || show_pending(&handle)) {
            log_error!("cannot schedule show on main thread: {error}");
        }
    }
}

/// Runs on the GTK main thread. Reloads config, positions the window, shows it
/// and hands the fresh payload to the frontend.
fn show_pending(app: &AppHandle) {
    let started = std::time::Instant::now();
    let state = app.state::<AppState>();
    if !state.frontend_ready.load(Ordering::SeqCst) {
        return;
    }
    let Some(request) = state.pending.lock().expect("pending lock").take() else {
        return;
    };
    let Some(window) = app.get_webview_window("main") else {
        log_error!("window `main` is missing; cannot show");
        return;
    };

    // Hot reload: read the config on every open. On failure keep the cached
    // config and log the error.
    let (config, reload_error) = match load(&state.config_path) {
        Ok(config) => {
            *state.cache.lock().expect("cache lock") = Some(config.clone());
            (Some(config), None)
        }
        Err(error) => {
            let message = error.to_string();
            log_error!(
                "config reload failed; using cached config if available:\n{}",
                message.trim_end()
            );
            (state.cache.lock().expect("cache lock").clone(), Some(message))
        }
    };

    let size = config
        .as_ref()
        .map(|config| config.general.window_size as f64)
        .unwrap_or(DEFAULT_WINDOW_SIZE as f64);
    let payload = match &config {
        Some(config) => {
            let initial_page = match &request.page {
                Some(page_id) if config.find_page(page_id).is_some() => Some(page_id.clone()),
                Some(page_id) => {
                    log_warn!(
                        "requested page '{page_id}' does not exist; opening at the page ring"
                    );
                    None
                }
                None => None,
            };
            FrontendPayload::from_config(
                config,
                request.hold,
                request.no_anim,
                request.dry_run,
                initial_page,
            )
        }
        None => FrontendPayload::error(
            reload_error.unwrap_or_else(|| "no valid config is available".into()),
            state.config_path.display().to_string(),
            request.hold,
            request.no_anim,
            request.dry_run,
        ),
    };

    *state.current_flags.lock().expect("flags lock") = CurrentFlags {
        dry_run: request.dry_run,
    };

    let platform = state
        .platform
        .lock()
        .expect("platform lock")
        .unwrap_or_else(platform::fallback);

    if let Err(error) = window.set_size(tauri::LogicalSize::new(size, size)) {
        log_error!("cannot resize window to {size}: {error}");
    }

    let (position, cursor_command, config_dir) = match &config {
        Some(config) => (
            config.general.position,
            config.general.cursor_command.clone(),
            config.config_dir.clone(),
        ),
        None => (Position::Center, None, state.config_path.parent().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))),
    };
    match platform::place_window(
        &window,
        platform,
        position,
        size,
        cursor_command.as_deref(),
        &config_dir,
    ) {
        Ok(summary) => log_debug!(
            "placement: x={:.1}, y={:.1}, monitor={:?}, relative={}",
            summary.x,
            summary.y,
            summary.monitor,
            summary.relative
        ),
        Err(error) => log_error!("cannot position window: {error:#}"),
    }

    match serde_json::to_string(&payload) {
        Ok(json) => {
            let script = format!("window.__rotaryShow && window.__rotaryShow({json});");
            if let Err(error) = window.eval(script) {
                log_error!("cannot deliver payload to frontend: {error}");
            }
        }
        Err(error) => log_error!("cannot serialize frontend payload: {error}"),
    }
    if let Err(error) = window.show() {
        log_error!("cannot show window: {error}");
    }
    platform::after_show(&window, platform);
    if let Err(error) = window.set_focus() {
        log_warn!("cannot focus window: {error}");
    }
    log_info!(
        "shown: page={:?}, hold={}, no_anim={}, dry_run={}, size={}, pipeline={}ms",
        request.page,
        request.hold,
        request.no_anim,
        request.dry_run,
        size,
        started.elapsed().as_millis()
    );
}

fn hide_or_exit(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.mode == RunMode::Daemon {
        if let Some(window) = app.get_webview_window("main") {
            if let Err(error) = window.hide() {
                log_error!("cannot hide daemon window: {error}");
            }
        }
        log_debug!("daemon window hidden (process stays resident)");
    } else {
        log_debug!("standalone instance exiting");
        app.exit(0);
    }
}

#[tauri::command]
pub fn frontend_ready(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    state.frontend_ready.store(true, Ordering::SeqCst);
    log_debug!("frontend reported ready");
    let has_pending = state.pending.lock().expect("pending lock").is_some();
    if has_pending {
        let handle = app.clone();
        app.run_on_main_thread(move || show_pending(&handle))
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn execute_item(app: AppHandle, page_id: String, item_id: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let config = state
        .cache
        .lock()
        .expect("cache lock")
        .clone()
        .ok_or_else(|| "no configuration is loaded".to_string())?;
    let page = config
        .find_page(&page_id)
        .ok_or_else(|| format!("page '{page_id}' is not in the current config"))?;
    let item = page
        .items
        .iter()
        .find(|item| item.id == item_id)
        .ok_or_else(|| format!("item '{item_id}' is not in page '{page_id}'"))?;
    let action = item.action.clone();
    let flags = *state.current_flags.lock().expect("flags lock");

    log_info!(
        "selected page={} item={} action={}",
        page_id,
        item_id,
        action.summary()
    );

    // Hide first so the UI disappears immediately and then run the action.
    if let Some(window) = app.get_webview_window("main") {
        if let Err(error) = window.hide() {
            log_error!("cannot hide window on selection: {error}");
        }
    }

    if flags.dry_run {
        log_info!("[test] dry-run: would execute {}", action.summary());
    } else if let Err(error) = execute_action(&action, &config.config_dir) {
        // Execution failures are logged; the wheel still closes as specified.
        log_error!("action failed: {error}");
    }

    if state.mode == RunMode::Standalone {
        app.exit(0);
    }
    Ok(())
}

#[tauri::command]
pub fn dismiss(app: AppHandle, reason: Option<String>) -> Result<(), String> {
    log_debug!("dismiss requested: {:?}", reason);
    hide_or_exit(&app);
    Ok(())
}
