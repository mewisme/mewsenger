use std::sync::atomic::{AtomicBool, Ordering};

use crate::{accounts, notifications};
use tauri::{
    menu::{MenuBuilder, MenuItemBuilder, Submenu, SubmenuBuilder},
    tray::{TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Manager, Window, WindowEvent,
};
use tauri_plugin_notification::NotificationExt;

const MAIN: &str = "main";
pub static TRAY_AVAILABLE: AtomicBool = AtomicBool::new(false);

/// Tray submenu with one entry per account.
pub struct AccountsMenu(pub Submenu<tauri::Wry>);

fn activates_main_on_toast(action: &str) -> bool {
    action == "tap"
}

fn is_messenger_fallback(notification: &tauri_plugin_notification::ActiveNotification) -> bool {
    notification
        .extra()
        .get("messenger_fallback")
        .and_then(|value| value.as_bool())
        == Some(true)
}

/// Opens the conversation a toast was created for in its account's page and
/// returns that account.
fn open_notification_thread(app: &AppHandle, notification_id: i32) -> Option<String> {
    let (account, url) = notifications::clicked_thread(app, notification_id)?;
    navigate_thread(app, &account, &url)?;
    Some(account)
}

/// Shows `url` in `account`'s Messenger page; None when the page is not there
/// or is not on a Messenger origin.
pub(crate) fn navigate_thread(app: &AppHandle, account: &str, url: &tauri::Url) -> Option<()> {
    let webview = app.get_webview(&accounts::remote_label(account))?;
    // A toast must not interrupt Messenger login or an external redirect.
    if !webview
        .url()
        .is_ok_and(|url| notifications::trusted(&url, webview.label()))
    {
        return None;
    }
    // This is a URL built and validated on the Rust side, never executable
    // text supplied by a notification or an external browser.
    let target = serde_json::to_string(url.as_str()).ok()?;
    // The page's router switches conversation without reloading Messenger;
    // a full navigation is only the fallback when the page script is absent.
    let _ = webview.eval(format!(
        "window.__mewOpenThread?.({target}) || window.location.assign({target});"
    ));
    Some(())
}

/// Shows a conversation of `account` from a chat head.
pub(crate) fn open_thread(app: &AppHandle, account: &str, thread: &str) -> Result<(), String> {
    if accounts::snapshot(app).account(account).is_none() {
        return Err("unknown account".into());
    }
    let url = notifications::thread_url(thread).ok_or("invalid conversation id")?;
    show_account(app, account);
    navigate_thread(app, account, &url);
    Ok(())
}

/// Whether the main window is in front of the user.
pub(crate) fn main_active(app: &AppHandle) -> bool {
    app.get_window(MAIN).is_some_and(|window| {
        window.is_visible().unwrap_or(false)
            && !window.is_minimized().unwrap_or(false)
            && window.is_focused().unwrap_or(false)
    })
}

/// The global shortcut: hides the main window when it is in front, shows it
/// otherwise. Without a tray a hidden window could not come back, so it is
/// minimized then.
pub(crate) fn toggle_main(app: &AppHandle) {
    if !main_active(app) {
        show_main(app);
        return;
    }
    hide_main(app);
}

/// Hides the main window to the tray, or minimizes it when there is no tray
/// (a hidden window could not come back then).
pub(crate) fn hide_main(app: &AppHandle) {
    if let Some(window) = app.get_window(MAIN) {
        if TRAY_AVAILABLE.load(Ordering::Relaxed) {
            let _ = window.hide();
        } else {
            let _ = window.minimize();
        }
    }
    crate::inbox::sync_heads(app);
}

fn show_window(window: &Window) {
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

pub(crate) fn show_main(app: &AppHandle) {
    // The chat panel holds one account's page; it goes back first.
    crate::panel::close(app);
    crate::inbox::heads_mode_off();
    crate::resume::remember(app, crate::resume::Last::Window);
    if let Some(window) = app.get_window(MAIN) {
        show_window(&window);
    }
    crate::report::notice(app);
}

/// Brings the main window to the front showing `account`'s tab, opening the
/// tab first when the account has none.
pub(crate) fn show_account(app: &AppHandle, account: &str) {
    let config = accounts::snapshot(app);
    if config.account(account).is_some() && config.shown_account() != account {
        let _ = accounts::activate(app, account);
    }
    show_main(app);
}

fn is_account_window(label: &str) -> bool {
    label == MAIN
}

/// Shows an account's tab and puts focus in its page.
pub(crate) fn open_account(app: &AppHandle, account: &str) {
    if accounts::snapshot(app).account(account).is_none() {
        return;
    }
    show_account(app, account);
    if let Some(webview) = app.get_webview(&accounts::remote_label(account)) {
        let _ = webview.set_focus();
    }
}

/// A WinRT toast created by this app was clicked.
pub(crate) fn activate_toast(app: &AppHandle, account: &str, notification_id: i32) {
    show_account(app, account);
    open_notification_thread(app, notification_id);
}

fn dispatch(app: &AppHandle, id: &str) {
    if let Some(account) = id.strip_prefix("open-account-") {
        open_account(app, account);
        return;
    }
    match id {
        "quit" => app.exit(0),
        "show" => show_main(app),
        "settings" => crate::shell::open_settings(app),
        _ => {}
    }
}

/// Rebuilds the tray "Accounts" entries from the stored account list.
pub fn sync_accounts_menu(app: &AppHandle) {
    let Some(menu) = app.try_state::<AccountsMenu>() else {
        return;
    };
    if let Ok(items) = menu.0.items() {
        for item in items {
            let _ = menu.0.remove(&item);
        }
    }
    for account in accounts::snapshot(app).accounts {
        let item =
            MenuItemBuilder::with_id(format!("open-account-{}", account.id), account.label())
                .build(app);
        match item {
            Ok(item) => {
                let _ = menu.0.append(&item);
            }
            Err(error) => log::warn!("could not add account menu item: {error}"),
        }
    }
}

pub fn setup(app: &mut App) -> tauri::Result<()> {
    // Windows only reports notification clicks while the toast is visible.
    // Never infer a conversation ID or promise Action Center activation.
    let notification_app = app.handle().clone();
    if let Err(error) = app.notification().on_action(move |action| {
        if activates_main_on_toast(action.action_id()) {
            let fallback = action
                .notification()
                .filter(|notification| is_messenger_fallback(notification))
                .and_then(|notification| {
                    open_notification_thread(&notification_app, notification.id())
                });
            match fallback {
                Some(account) => show_account(&notification_app, &account),
                None => show_main(&notification_app),
            }
        }
    }) {
        log::warn!("could not register notification actions: {error}");
    }
    let accounts_menu = SubmenuBuilder::with_id(app, "accounts", "Accounts").build()?;
    app.manage(AccountsMenu(accounts_menu.clone()));
    let menu = MenuBuilder::new(app)
        .text("show", "Open Mewsenger")
        .item(&accounts_menu)
        .separator()
        .text("settings", "Settings…")
        .separator()
        .text("quit", "Quit")
        .build()?;
    app.on_menu_event(|app, event| dispatch(app, event.id().as_ref()));
    let icon = app.default_window_icon().cloned();
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Mewsenger")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::DoubleClick { .. } = event {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = icon {
        tray = tray.icon(icon);
    }
    tray.build(app)?;
    sync_accounts_menu(app.handle());
    TRAY_AVAILABLE.store(true, Ordering::Relaxed);
    Ok(())
}

pub fn set_tray_tooltip(app: &AppHandle, unread: usize) {
    let Some(tray) = app.tray_by_id("main") else {
        return;
    };
    let text = if unread == 0 {
        "Mewsenger".to_string()
    } else {
        format!("Mewsenger - {unread} unread")
    };
    let _ = tray.set_tooltip(Some(text));
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    match (window.label(), event) {
        (crate::inbox::HEADS, WindowEvent::Moved(position)) => {
            crate::inbox::heads_moved(window.app_handle(), *position);
            return;
        }
        (MAIN, WindowEvent::Focused(_)) => crate::inbox::sync_heads(window.app_handle()),
        // Alt+F4 or the system menu: the page goes back to the main window first,
        // or it would be destroyed with the panel.
        (crate::panel::PANEL, WindowEvent::CloseRequested { api, .. }) => {
            api.prevent_close();
            let app = window.app_handle().clone();
            std::thread::spawn(move || crate::panel::close(&app));
            return;
        }
        // The heads too: the focus may leave the app from there with the panel open.
        (crate::panel::PANEL | crate::inbox::HEADS, WindowEvent::Focused(false)) => {
            let app = window.app_handle().clone();
            if crate::prefs::current(&app).heads_panel_close_on_blur {
                std::thread::spawn(move || crate::panel::blurred(&app));
            }
            return;
        }
        _ => {}
    }
    if !is_account_window(window.label()) {
        return;
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        let app = window.app_handle();
        if crate::prefs::current(app).close_to_heads {
            // The window is hidden, not closed; the chat heads stay up.
            api.prevent_close();
            let _ = window.hide();
            crate::inbox::enter_heads_mode(app);
            return;
        }
        if TRAY_AVAILABLE.load(Ordering::Relaxed) && crate::prefs::current(app).close_to_tray {
            api.prevent_close();
            let _ = window.hide();
            crate::resume::remember(app, crate::resume::Last::Tray);
            crate::inbox::sync_heads(app);
        } else {
            // Settings or a popup may still be open; closing the main window
            // ends the app.
            api.prevent_close();
            app.exit(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{activates_main_on_toast, is_account_window, is_messenger_fallback};

    #[test]
    fn toast_activation_only_handles_direct_taps() {
        assert!(activates_main_on_toast("tap"));
        assert!(!activates_main_on_toast("dismiss"));
        assert!(!activates_main_on_toast("reply"));
        assert!(!activates_main_on_toast(""));
    }

    #[test]
    fn closing_the_main_window_hides_it_but_other_windows_close() {
        assert!(is_account_window("main"));
        assert!(!is_account_window("acct-a2"));
        assert!(!is_account_window("settings"));
        assert!(!is_account_window("popup-1"));
    }

    #[test]
    fn only_app_generated_fallback_toasts_can_route_a_chat() {
        let ours: tauri_plugin_notification::ActiveNotification =
            serde_json::from_value(serde_json::json!({
                "id": 17, "extra": { "messenger_fallback": true }
            }))
            .unwrap();
        let other: tauri_plugin_notification::ActiveNotification =
            serde_json::from_value(serde_json::json!({
                "id": 17, "extra": { "messenger_fallback": false }
            }))
            .unwrap();
        let missing: tauri_plugin_notification::ActiveNotification =
            serde_json::from_value(serde_json::json!({
                "id": 17
            }))
            .unwrap();
        assert!(is_messenger_fallback(&ours));
        assert!(!is_messenger_fallback(&other));
        assert!(!is_messenger_fallback(&missing));
    }
}
