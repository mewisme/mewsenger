mod accent;
mod accounts;
mod appid;
mod desktop;
mod diagnostics;
mod downloads;
mod health;
mod hotkey;
mod inbox;
mod links;
mod logging;
mod mcp;
mod mcp_stdio;
mod mcp_tools;
mod migrate;
mod motion;
mod notifications;
mod panel;
mod prefs;
mod presence;
mod report;
mod resume;
mod shell;
mod site;
mod telemetry;
mod toast;
mod translate;
mod updater;

use std::sync::atomic::{AtomicUsize, Ordering};

use tauri::{
    webview::{NewWindowFeatures, NewWindowResponse},
    AppHandle, Manager, Runtime, Url, WebviewUrl, WebviewWindowBuilder, WindowBuilder, WindowEvent,
};
use tauri_plugin_positioner::{Position, WindowExt};

/// The page script: every part of src/inject, joined in file-name order by
/// build.rs. The numbers leave room to slot a new part between two others.
pub(crate) const INJECT_SCRIPT: &str = include_str!(concat!(env!("OUT_DIR"), "/inject.js"));

fn open_popup<R: Runtime>(
    app: &AppHandle<R>,
    url: Url,
    features: NewWindowFeatures,
) -> NewWindowResponse<R> {
    if !links::opens_in_app(&url) {
        links::open_external(app, &url);
        return NewWindowResponse::Deny;
    }

    static NEXT_POPUP: AtomicUsize = AtomicUsize::new(1);
    let label = format!("popup-{}", NEXT_POPUP.fetch_add(1, Ordering::Relaxed));
    let navigation_app = app.clone();
    let popup_app = app.clone();
    let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title("Mewsenger")
        .window_features(features)
        .initialization_script(site::current().prelude())
        .initialization_script(INJECT_SCRIPT)
        .on_navigation(move |url| links::allow_navigation(&navigation_app, url))
        .on_new_window(move |url, features| open_popup(&popup_app, url, features))
        .on_download(downloads::handler(app.clone()));

    match builder.build() {
        Ok(window) => NewWindowResponse::Create { window },
        Err(err) => {
            log::warn!("could not open Messenger popup: {err}");
            NewWindowResponse::Deny
        }
    }
}

/// `mewsenger --mcp-stdio`: the MCP server's stdio entry (see mcp_stdio.rs).
/// Returns the exit code, or `None` when the arguments ask for the app.
pub fn mcp_stdio_requested() -> Option<i32> {
    std::env::args()
        .any(|arg| arg == "--mcp-stdio")
        .then(mcp_stdio::run)
}

pub fn run() {
    logging::hook_panics();
    let commands: Box<dyn Fn(tauri::ipc::Invoke) -> bool + Send + Sync> =
        Box::new(tauri::generate_handler![
            notifications::notification_event,
            notifications::test_notification,
            shell::show_settings,
            shell::select_settings,
            prefs::get_preferences,
            prefs::set_preference,
            prefs::set_theme_preference,
            prefs::set_update_schedule,
            prefs::set_choice_preference,
            prefs::set_heads_ring,
            links::open_project_link,
            downloads::reveal_last_download,
            updater::get_update_state,
            updater::check_update,
            updater::install_update,
            diagnostics::get_diagnostics,
            accounts::list_accounts,
            accounts::add_account,
            accounts::remove_account,
            accounts::open_account,
            accounts::close_tab,
            accounts::move_tab,
            accounts::tab_shortcut,
            accounts::open_tab_menu,
            accounts::close_tab_menu,
            accounts::set_account_muted,
            inbox::list_inbox,
            panel::open_panel,
            panel::panel_action,
            motion::get_motion,
            inbox::end_peek,
            inbox::dismiss_head,
            inbox::heads_action,
            mcp::mcp_info,
            mcp::mcp_regenerate_token,
            translate::translate_text,
            report::get_support_state,
            report::set_telemetry_consent,
            report::dismiss_support_notice,
            report::create_report,
            report::save_report,
            report::send_report,
            logging::log_view_error
        ]);
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            log::info!("started again while running");
            desktop::show_main(app);
        }))
        .manage(std::sync::Mutex::new(notifications::Registry::default()))
        .manage(std::sync::Mutex::new(downloads::DownloadState::default()))
        .manage(std::sync::Mutex::new(inbox::Inbox::default()))
        .invoke_handler(move |invoke| {
            logging::command(
                invoke.message.command(),
                invoke.message.webview_ref().label(),
            );
            commands(invoke)
        })
        .on_window_event(|window, event| {
            desktop::on_window_event(window, event);
            if matches!(
                event,
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }
            ) {
                if window.label() == "main" {
                    shell::queue_resize(window.app_handle());
                }
            }
        })
        .plugin(tauri_plugin_positioner::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(|app| {
            migrate::run(app.handle());
            logging::init(app.handle());
            let previous = logging::begin(app.handle());
            report::init(app.handle(), previous);
            appid::register(app.handle());
            let saved = prefs::load(app.handle());
            prefs::apply_theme(app.handle(), saved.theme);
            if let Err(error) = hotkey::apply(app.handle(), saved.hotkey) {
                log::warn!("could not register the global shortcut: {error}");
            }
            app.manage(std::sync::Mutex::new(saved));
            app.manage(std::sync::Mutex::new(accounts::load(app.handle())));
            inbox::load_last(app.handle());
            app.manage(std::sync::Mutex::new(mcp::load(app.handle())));
            let updater_configured = updater::configured(app.handle());
            app.manage(std::sync::Mutex::new(updater::initial_state(
                updater_configured,
            )));
            if updater_configured {
                app.handle()
                    .plugin(tauri_plugin_updater::Builder::new().build())?;
                updater::start_scheduler(app.handle().clone());
            }
            let window = WindowBuilder::new(app, "main")
                .title("Mewsenger")
                .inner_size(800.0, 600.0)
                .min_inner_size(800.0, 600.0)
                .decorations(false)
                .visible(false)
                .build()?;
            window.move_window(Position::Center).unwrap();
            logging::watch_session_end(&window);
            // A missing system tray must never prevent Messenger from starting.
            if let Err(error) = desktop::setup(app) {
                log::warn!("could not initialize desktop menu/tray: {error}");
            }
            // WebView2 child creation can deadlock from Tauri's synchronous setup
            // and event callbacks; the layout is mounted from a worker.
            let _ = panel::MAIN_THREAD.set(std::thread::current().id());
            let tray = desktop::TRAY_AVAILABLE.load(std::sync::atomic::Ordering::Relaxed);
            let started_hidden = std::env::args().any(|arg| arg == "--minimized");
            let left = prefs::current(app.handle())
                .restore_last_view
                .then(|| resume::saved(app.handle()))
                .flatten();
            log::info!("starting with tray {tray}, minimized {started_hidden}");
            let show = match left {
                Some(resume::Last::Window) => true,
                // The heads are the way back in; the tray needs to exist for the last one.
                Some(resume::Last::Heads) => false,
                Some(resume::Last::Tray) => shell::should_show_on_start(true, tray),
                None => shell::should_show_on_start(started_hidden, tray),
            };
            shell::apply_layout(app.handle(), show);
            if left == Some(resume::Last::Heads) {
                inbox::enter_heads_mode(app.handle());
            }
            presence::start(app.handle());
            motion::start(app.handle());
            mcp::sync(app.handle());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_, event| {
            // An update that was downloaded is installed as the app ends.
            if matches!(event, tauri::RunEvent::Exit) {
                logging::end();
                updater::install_staged();
            }
        });
}
