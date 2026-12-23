//! The chat panel: a head opens its chat in a small phone-sized window beside
//! the column of heads, instead of bringing the main window up.
//!
//! The account's own Messenger page is moved into the panel (reparented), not
//! loaded a second time, so the session, notifications and typed-but-unsent
//! text stay where they are. Closing the panel moves the page back to the
//! main window.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, PhysicalPosition};

use crate::shell::LocalKind;
use crate::{accounts, desktop, inbox, notifications, shell};

pub const PANEL: &str = "panel";
pub const PANEL_BAR: &str = "panelbar";

const PANEL_W: f64 = 380.0;
/// The bar (32) plus a 640 tall Messenger page.
const PANEL_H: f64 = 672.0;
const BAR_H: f64 = 32.0;
/// Messenger keeps 32 px at the bottom of its viewport empty; the page is made
/// that much taller than the panel, so the empty strip falls outside it.
const PAGE_OVERHANG: f64 = 32.0;
const PANEL_GAP: f64 = 8.0;
/// How long focus may take to land after it left one view.
const BLUR_SETTLE: std::time::Duration = std::time::Duration::from_millis(100);

/// The chat in the panel (account, thread).
static OPEN: Mutex<Option<(String, String)>> = Mutex::new(None);
/// Where the column of heads stood when the panel was placed beside it.
static PLACED_BESIDE: Mutex<Option<(i32, i32)>> = Mutex::new(None);

/// Closes the panel when the column of heads is no longer where the panel was
/// put beside it (the user dragged it).
pub fn column_moved(app: &AppHandle) {
    let placed = PLACED_BESIDE.lock().ok().and_then(|p| *p);
    if let (Some((x, y)), Some((nx, ny))) = (placed, inbox::column_position(app)) {
        if (x - nx).abs() > 2 || (y - ny).abs() > 2 {
            close(app);
        }
    }
}

/// Whether a window may hold Messenger pages: the main window, or the panel
/// while it borrows one.
pub(crate) fn hosts_pages(window_label: &str) -> bool {
    window_label == "main" || window_label == PANEL
}

pub fn is_open() -> bool {
    OPEN.lock().is_ok_and(|open| open.is_some())
}

pub fn open_chat() -> Option<(String, String)> {
    OPEN.lock().ok().and_then(|open| open.clone())
}

fn set_open(chat: Option<(String, String)>) {
    if let Ok(mut open) = OPEN.lock() {
        *open = chat;
    }
}

/// Whether the focused panel shows this very chat.
pub fn focused_on(app: &AppHandle, account: &str, thread: Option<&str>) -> bool {
    focused_account(app).as_deref() == Some(account)
        && open_chat().is_some_and(|(_, t)| Some(t.as_str()) == thread)
}

/// The account whose page is in the panel while the panel has the keyboard.
pub fn focused_account(app: &AppHandle) -> Option<String> {
    let (account, _) = open_chat()?;
    let window = app.get_window(PANEL)?;
    (window.is_visible().unwrap_or(false) && window.is_focused().unwrap_or(false))
        .then_some(account)
}

/// Where the panel's top left goes (physical pixels): beside the column of
/// heads on the side with room, level with the head, inside `area`
/// (x, y, width, height).
pub fn panel_place(
    column: (i32, i32, i32, i32),
    head_top: i32,
    panel: (i32, i32),
    gap: i32,
    area: (i32, i32, i32, i32),
) -> (i32, i32) {
    let (cx, _, cw, _) = column;
    let (pw, ph) = panel;
    let (ax, ay, aw, ah) = area;
    let on_right_half = cx + cw / 2 >= ax + aw / 2;
    let left_of = cx - gap - pw;
    let right_of = cx + cw + gap;
    let fits = |x: i32| x >= ax && x + pw <= ax + aw;
    let preferred = if on_right_half { left_of } else { right_of };
    let other = if on_right_half { right_of } else { left_of };
    let x = if fits(preferred) {
        preferred
    } else if fits(other) {
        other
    } else {
        preferred
    };
    let x = x.clamp(ax, (ax + aw - pw).max(ax));
    let y = head_top.clamp(ay, (ay + ah - ph).max(ay));
    (x, y)
}

#[derive(Serialize, Clone)]
struct Changed<'a> {
    account: &'a str,
    thread: &'a str,
    title: &'a str,
}

fn bar_query(account: &str, thread: &str, title: &str) -> String {
    let mut url = tauri::Url::parse("tauri://localhost/").expect("a fixed address");
    url.query_pairs_mut()
        .append_pair("view", "panelbar")
        .append_pair("account", account)
        .append_pair("thread", thread)
        .append_pair("title", title);
    url.query().unwrap_or_default().to_string()
}

#[cfg(windows)]
fn style_window(window: &tauri::Window, reduce_motion: bool) {
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
    };
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = hwnd.0 as _;
    // SAFETY: the handle is of a window this app just made; the value passed
    // is a 4 byte BOOL, the size the attribute takes.
    unsafe {
        // Not in Alt+Tab, like the heads.
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_TOOLWINDOW as isize);
        let disabled: i32 = i32::from(reduce_motion);
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED as u32,
            &disabled as *const i32 as *const core::ffi::c_void,
            4,
        );
    }
}

#[cfg(not(windows))]
fn style_window(_window: &tauri::Window, _reduce_motion: bool) {}

/// Moves a page into another window. Tauri holds a lock on the page while it
/// asks the main thread to do the move, and the main thread takes that same
/// lock whenever it lays the page out; asked from a worker, the two wait for
/// each other. Done on the main thread the move needs no round trip.
/// The thread that runs the event loop, noted at startup: a move asked from it
/// is done in place, since it could not answer its own request.
pub static MAIN_THREAD: std::sync::OnceLock<std::thread::ThreadId> = std::sync::OnceLock::new();

fn move_page(
    app: &AppHandle,
    webview: &tauri::Webview,
    window: &tauri::Window,
) -> Result<(), String> {
    if MAIN_THREAD.get() == Some(&std::thread::current().id()) {
        return webview.reparent(window).map_err(|e| e.to_string());
    }
    let (done, wait) = std::sync::mpsc::channel();
    let (webview, window) = (webview.clone(), window.clone());
    app.run_on_main_thread(move || {
        let _ = done.send(webview.reparent(&window).map_err(|e| e.to_string()));
    })
    .map_err(|e| e.to_string())?;
    wait.recv_timeout(std::time::Duration::from_secs(10))
        .map_err(|_| "the page did not move".to_string())?
}

/// Opens `thread` of `account` in the panel; clicking the same head again
/// closes it.
pub fn open(app: &AppHandle, account: &str, thread: &str) {
    if open_chat().is_some_and(|(a, t)| a == account && t == thread) {
        close(app);
        return;
    }
    if open_chat().is_some_and(|(a, _)| a != account) {
        close(app);
    }
    let Some(url) = notifications::thread_url(thread) else {
        return;
    };
    let title = inbox::chat_title(app, account, thread).unwrap_or_default();
    let Some(webview) = app.get_webview(&accounts::remote_label(account)) else {
        // The account's page is gone: the full window is the only place left.
        let _ = desktop::open_thread(app, account, thread);
        return;
    };
    if open_chat().is_some() {
        // Another chat of the same account: the page stays where it is.
        desktop::navigate_thread(app, account, &url);
        set_open(Some((account.to_string(), thread.to_string())));
        let _ = app.emit_to(
            PANEL_BAR,
            "panel-changed",
            Changed {
                account,
                thread,
                title: &title,
            },
        );
        inbox::end_peek_for(app, account, thread);
        inbox::changed(app);
        // The click on the head took the keyboard: back to the chat.
        if let Some(window) = app.get_window(PANEL) {
            let _ = window.set_focus();
        }
        let _ = webview.set_focus();
        return;
    }
    wait_gone(app);
    let window = match app.get_window(PANEL) {
        Some(window) => window,
        None => match tauri::window::WindowBuilder::new(app, PANEL)
            .title("Mewsenger")
            .inner_size(PANEL_W, PANEL_H)
            .decorations(false)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .shadow(true)
            .visible(false)
            .build()
        {
            Ok(window) => window,
            Err(error) => {
                log::warn!("could not open the chat panel: {error}");
                return;
            }
        },
    };
    style_window(
        &window,
        crate::motion::current(app) == crate::prefs::Motion::Reduce,
    );
    if window.get_webview(PANEL_BAR).is_none() {
        if let Err(error) = window.add_child(
            shell::local_builder(PANEL_BAR.into(), &bar_query(account, thread, &title)),
            LogicalPosition::new(0.0, 0.0),
            LogicalSize::new(PANEL_W, BAR_H),
        ) {
            log::warn!("could not add the chat panel bar: {error}");
            let _ = window.destroy();
            return;
        }
    }
    if let Err(error) = move_page(app, &webview, &window) {
        log::warn!("could not move the chat into the panel: {error}");
        let _ = window.destroy();
        return;
    }
    // One call: wry still maps a moved page's position to its first window, so
    // set_size alone would put that wrong position back.
    let _ = webview.set_bounds(tauri::Rect {
        position: LogicalPosition::new(0.0, BAR_H).into(),
        size: LogicalSize::new(PANEL_W, PANEL_H - BAR_H + PAGE_OVERHANG).into(),
    });
    let _ = webview.eval("window.__mewSetPanel && window.__mewSetPanel(true)");
    desktop::navigate_thread(app, account, &url);

    let scale = window.scale_factor().unwrap_or(1.0);
    let panel = (
        (PANEL_W * scale).round() as i32,
        (PANEL_H * scale).round() as i32,
    );
    let gap = (PANEL_GAP * scale).round() as i32;
    let (x, y) = match inbox::head_spot(app, account, thread) {
        Some(spot) => {
            if let Ok(mut placed) = PLACED_BESIDE.lock() {
                *placed = Some((spot.column.0, spot.column.1));
            }
            panel_place(spot.column, spot.head_top, panel, gap, spot.area)
        }
        None => (100, 100),
    };
    crate::health::panel_opened();
    set_open(Some((account.to_string(), thread.to_string())));
    inbox::end_peek_for(app, account, thread);
    let _ = window.set_position(PhysicalPosition::new(x, y));
    let _ = window.show();
    let _ = window.set_focus();
    let _ = webview.set_focus();
    inbox::changed(app);
}

/// Moves the chat back to the main window and closes the panel.
pub fn close(app: &AppHandle) {
    let Some((account, _)) = open_chat() else {
        return;
    };
    crate::health::panel_closed();
    set_open(None);
    if let Ok(mut placed) = PLACED_BESIDE.lock() {
        *placed = None;
    }
    if let (Some(webview), Some(main)) = (
        app.get_webview(&accounts::remote_label(&account)),
        app.get_window("main"),
    ) {
        let _ = webview.eval("window.__mewSetPanel && window.__mewSetPanel(false)");
        if let Err(error) = move_page(app, &webview, &main) {
            log::warn!("could not move the chat back: {error}");
        }
        let _ = shell::resize(&main);
    }
    // Destroyed, not hidden: a hidden window keeps a web process alive.
    if let Some(window) = app.get_window(PANEL) {
        let _ = window.destroy();
    }
    wait_gone(app);
    inbox::changed(app);
}

/// The panel or the column of heads was told it lost the focus. Tauri says so
/// too when the focus only moves between the panel's own views (the page came
/// from the main window and still reports to that window's focus record), so
/// the window in front decides.
pub fn blurred(app: &AppHandle) {
    std::thread::sleep(BLUR_SETTLE);
    if !in_front(app) {
        let _one_at_a_time = BUSY.lock();
        close(app);
    }
}

/// The windows a click keeps the panel open in: itself, and the heads, whose
/// clicks say themselves what happens to it (closing it here would let the same
/// click open it again).
const KEEPS_OPEN: [&str; 2] = [PANEL, inbox::HEADS];

/// Whether the window in front is one of those, or a dialog one of them owns.
/// With no window in front at all the focus is still on its way, which is not a
/// click elsewhere.
#[cfg(windows)]
fn in_front(app: &AppHandle) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetForegroundWindow, GA_ROOTOWNER,
    };
    // SAFETY: both calls only read; a null or gone handle gives null.
    let front = unsafe { GetAncestor(GetForegroundWindow(), GA_ROOTOWNER) };
    front.is_null()
        || KEEPS_OPEN.iter().any(|label| {
            app.get_window(label)
                .and_then(|window| window.hwnd().ok())
                .is_some_and(|hwnd| std::ptr::eq(front, hwnd.0 as _))
        })
}

#[cfg(not(windows))]
fn in_front(app: &AppHandle) -> bool {
    KEEPS_OPEN.iter().any(|label| {
        app.get_window(label)
            .is_some_and(|window| window.is_focused().unwrap_or(false))
    })
}

/// Destroying a window is asynchronous: a new panel made under the same label
/// before the old one is gone would be moved into a window that is closing.
fn wait_gone(app: &AppHandle) {
    for _ in 0..40 {
        if app.get_window(PANEL).is_none() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Opens and closes one at a time: a second click while the first is still
/// moving the page would otherwise race it.
static BUSY: Mutex<()> = Mutex::new(());

/// The page in the panel opened another chat (from its own list): the panel
/// and its head now stand for that chat.
pub fn follow(app: &AppHandle, account: &str, thread: &str, title: &str) {
    let changed = {
        let Ok(mut open) = OPEN.lock() else {
            return;
        };
        match open.as_mut() {
            Some((a, t)) if a == account && t != thread => {
                *t = thread.to_string();
                true
            }
            _ => false,
        }
    };
    if changed {
        let _ = app.emit_to(
            PANEL_BAR,
            "panel-changed",
            Changed {
                account,
                thread,
                title,
            },
        );
        inbox::end_peek_for(app, account, thread);
    }
}

/// A dialog opened or closed in the panel's page. Dialogs are fixed to the page's
/// height, so while one is open the page ends where the panel does.
pub fn dialog(app: &AppHandle, account: &str, open: bool) {
    match open_chat() {
        Some((a, _)) if a == account => {}
        _ => return,
    }
    let Some(webview) = app.get_webview(&accounts::remote_label(account)) else {
        return;
    };
    let overhang = if open { 0.0 } else { PAGE_OVERHANG };
    let _ = webview.set_bounds(tauri::Rect {
        position: LogicalPosition::new(0.0, BAR_H).into(),
        size: LogicalSize::new(PANEL_W, PANEL_H - BAR_H + overhang).into(),
    });
}

/// The page in the panel shows its chat list (the back arrow) or a chat again:
/// the bar says the app's name for the list, the chat's name for a chat.
pub fn show_list(app: &AppHandle, account: &str, list: bool) {
    let Some((open_account, thread)) = open_chat() else {
        return;
    };
    if open_account != account {
        return;
    }
    let title = if list {
        "Mewsenger".to_string()
    } else {
        inbox::chat_title(app, account, &thread).unwrap_or_default()
    };
    let _ = app.emit_to(
        PANEL_BAR,
        "panel-changed",
        Changed {
            account,
            thread: &thread,
            title: &title,
        },
    );
}

/// The account's tab closed or the account was removed.
pub fn account_gone(app: &AppHandle, account: &str) {
    if open_chat().is_some_and(|(a, _)| a == account) {
        close(app);
    }
}

/// The panel's chat on the whole window: panel closes, main shows that chat.
pub fn expand(app: &AppHandle) {
    let Some((account, thread)) = open_chat() else {
        return;
    };
    close(app);
    if let Err(error) = desktop::open_thread(app, &account, &thread) {
        log::warn!("could not open the chat: {error}");
    }
    inbox::dismiss(app, &account, &thread);
}

/// Opens a chat of a head in the panel.
#[tauri::command]
pub fn open_panel(
    webview: tauri::Webview,
    app: AppHandle,
    account: String,
    thread: String,
) -> Result<(), String> {
    inbox::views(&webview, &[LocalKind::Heads])?;
    if !accounts::valid_id(&account) || accounts::snapshot(&app).account(&account).is_none() {
        return Err("unknown account".into());
    }
    if !notifications::routable_thread(&thread) {
        return Err("invalid conversation id".into());
    }
    // Creating a window and moving a page must not block the event loop.
    std::thread::spawn(move || {
        let _one_at_a_time = BUSY.lock();
        open(&app, &account, &thread);
    });
    Ok(())
}

/// The panel bar's buttons: "expand" opens the chat in the full window, "close" closes the panel.
#[tauri::command]
pub fn panel_action(webview: tauri::Webview, app: AppHandle, action: String) -> Result<(), String> {
    if !shell::local_webview(&webview, &[LocalKind::PanelBar]) {
        return Err("local view required".into());
    }
    match action.as_str() {
        "close" => {
            std::thread::spawn(move || {
                let _one_at_a_time = BUSY.lock();
                close(&app);
            });
        }
        "expand" => {
            std::thread::spawn(move || {
                let _one_at_a_time = BUSY.lock();
                expand(&app);
            });
        }
        _ => return Err("unknown action".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::panel_place;

    const AREA: (i32, i32, i32, i32) = (0, 0, 1920, 1040);
    const PANEL: (i32, i32) = (380, 672);

    #[test]
    fn the_panel_opens_beside_the_column_on_the_side_with_room() {
        // Column against the right edge: the panel goes to its left.
        assert_eq!(
            panel_place((1852, 300, 68, 200), 300, PANEL, 8, AREA),
            (1852 - 8 - 380, 300)
        );
        // Column against the left edge: to its right.
        assert_eq!(
            panel_place((0, 300, 68, 200), 300, PANEL, 8, AREA),
            (68 + 8, 300)
        );
    }

    #[test]
    fn the_panel_never_leaves_the_screen() {
        // A head near the bottom lifts the panel up.
        assert_eq!(
            panel_place((1852, 900, 68, 100), 900, PANEL, 8, AREA).1,
            1040 - 672
        );
        // Not enough width on either side: it is squeezed into the area.
        let (x, _) = panel_place((200, 0, 68, 100), 0, PANEL, 8, (0, 0, 400, 1040));
        assert!((0..=400 - 380).contains(&x));
    }
}
