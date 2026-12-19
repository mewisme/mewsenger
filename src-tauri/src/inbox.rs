//! The unread chats Messenger pages report, and the two views that list them:
//! the tray flyout and the floating chat heads. The pages send a bounded list
//! (see inject/55-inbox.js); this module validates it, applies the privacy
//! choices, and tells the views.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use std::sync::atomic::AtomicBool;

use crate::prefs::{FlyoutMode, Prefs, Ring};
use crate::shell::LocalKind;
use crate::{accounts, desktop, notifications, shell};

pub const FLYOUT: &str = "flyout";
pub const HEADS: &str = "heads";

const MAX_ITEMS: usize = 20;
/// Chats the flyout lists in its "recent" mode.
const MAX_RECENT: usize = 30;
/// Bubbles drawn at once; the rest is one "+N" bubble.
const MAX_HEADS: usize = 6;

const FLYOUT_WIDTH: f64 = 340.0;
const FLYOUT_HEIGHT: f64 = 440.0;
const FLYOUT_MARGIN: f64 = 8.0;
/// A click on the tray icon takes focus from the flyout, which hides it; the
/// same click must not show it again.
const FLYOUT_REOPEN_GUARD: Duration = Duration::from_millis(300);

/// How long a hidden flyout is kept before its window is destroyed.
const FLYOUT_KEEP: Duration = Duration::from_secs(60);
const HEAD_GAP: f64 = 10.0;
const HEAD_PADDING: f64 = 10.0;
/// Sideways room around a bubble: enough for the close button that hangs off
/// its corner, so a docked bubble sits almost against the screen edge.
const HEAD_SIDE: f64 = 6.0;
fn heads_width(size: f64) -> f64 {
    size + 2.0 * HEAD_SIDE
}
/// The window has stopped moving when no move came for this long.
const HEADS_SETTLE: Duration = Duration::from_millis(180);
/// How the window glides to its edge.
const DOCK_STEPS: u32 = 10;
const DOCK_STEP: Duration = Duration::from_millis(14);

fn yes() -> bool {
    true
}

/// One chat, as a page reports it.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct Item {
    pub thread: String,
    pub title: String,
    pub snippet: String,
    pub picture: Option<String>,
    /// Time of the last message, in milliseconds; 0 when the page does not know.
    pub at: u64,
    pub group: bool,
    /// Whether the chat is unread; the list of unread chats says so itself.
    #[serde(default = "yes")]
    pub unread: bool,
}

/// What a view lists.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Source {
    /// Every unread chat.
    Unread,
    /// The newest chats, read or not.
    Recent,
    /// Unread chats as chat heads: closed heads and muted accounts left out.
    Heads,
}

/// What the tray flyout lists, as chosen in Settings.
fn flyout_source(prefs: &Prefs) -> Source {
    match prefs.flyout_mode {
        FlyoutMode::Unread => Source::Unread,
        FlyoutMode::Recent => Source::Recent,
    }
}

/// Set while the main window was closed into chat heads: the bubbles stay on
/// screen, with one to bring the window back, until the user leaves.
static HEADS_MODE: AtomicBool = AtomicBool::new(false);

/// The chat an account last had open, kept across restarts so the chat heads
/// can show it while the window is closed.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct LastChat {
    pub thread: String,
    pub title: String,
    pub picture: Option<String>,
    pub group: bool,
}

#[derive(Default)]
pub struct Inbox {
    /// The chat each account last had open.
    last: HashMap<String, LastChat>,
    items: HashMap<String, Vec<Item>>,
    /// The newest chats of each account, read or not.
    recent: HashMap<String, Vec<Item>>,
    /// Chat heads the user closed, with the time of the message they closed:
    /// a newer message brings the head back.
    dismissed: HashMap<(String, String), u64>,
}

/// An unread chat as a view lists it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Entry {
    pub account: String,
    pub account_name: String,
    #[serde(flatten)]
    pub item: Item,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct View {
    pub entries: Vec<Entry>,
    /// Unread chats beyond `entries`.
    pub more: usize,
    /// Diameter of a chat head, in logical pixels.
    pub size: u32,
    /// What the flyout lists.
    pub mode: FlyoutMode,
    /// The chat heads carry a bubble that brings the window back.
    pub launcher: bool,
    /// What that bubble shows: the chat last open in the account last shown.
    /// None draws the app icon.
    pub last: Option<Entry>,
    pub ring: Ring,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn plain(text: &str, max: usize) -> bool {
    text.len() <= max && !text.chars().any(|c| c.is_control())
}

/// Checks what a page sent: bounded, no control characters, routable thread
/// ids, https pictures only. A bad picture is dropped, anything else rejects
/// the whole list.
pub fn clean(items: Vec<Item>) -> Result<Vec<Item>, String> {
    if items.len() > MAX_ITEMS {
        return Err("too many conversations".into());
    }
    let mut seen = HashSet::new();
    let mut cleaned = Vec::with_capacity(items.len());
    for mut item in items {
        if !notifications::routable_thread(&item.thread) || !seen.insert(item.thread.clone()) {
            return Err("invalid conversation id".into());
        }
        if !plain(&item.title, 140) || !plain(&item.snippet, 300) {
            return Err("invalid conversation text".into());
        }
        if item.picture.as_deref().is_some_and(|url| !last_picture_ok(url)) {
            item.picture = None;
        }
        cleaned.push(item);
    }
    Ok(cleaned)
}

/// What a view may show under the privacy choices: no last message when
/// previews are off, no pictures when they are hidden, nothing but a
/// placeholder in redact mode.
pub fn apply_privacy(mut item: Item, prefs: &Prefs) -> Item {
    if !prefs.notification_preview || prefs.redact_mode {
        item.snippet.clear();
    }
    if prefs.hide_avatars || prefs.redact_mode {
        item.picture = None;
    }
    if prefs.redact_mode {
        item.title = "•••".into();
    }
    item
}

fn account_label(app: &AppHandle, id: &str) -> String {
    let config = accounts::snapshot(app);
    config
        .account(id)
        .map(|a| {
            a.display_name
                .clone()
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| a.name.clone())
        })
        .unwrap_or_default()
}

/// Newest first, across accounts.
fn entries(app: &AppHandle, source: Source) -> View {
    let heads = source == Source::Heads;
    let prefs = crate::prefs::current(app);
    let size = prefs.heads_size.pixels();
    let config = accounts::snapshot(app);
    let launcher = heads && HEADS_MODE.load(Ordering::Acquire);
    let view = |entries: Vec<Entry>, more: usize, last: Option<Entry>| View {
        entries,
        more,
        size,
        mode: prefs.flyout_mode,
        launcher,
        last,
        ring: prefs.heads_ring,
    };
    let mut all: Vec<Entry> = Vec::new();
    let mut last: Option<Entry> = None;
    {
        let Some(state) = app.try_state::<Mutex<Inbox>>() else {
            return view(vec![], 0, None);
        };
        let Ok(inbox) = state.lock() else {
            return view(vec![], 0, None);
        };
        if launcher {
            // The chat last open in the tab last shown; failing that, the one
            // at the top of that tab's list.
            let account = config.shown_account();
            let chosen = inbox
                .last
                .get(account)
                .map(|chat| Item {
                    thread: chat.thread.clone(),
                    title: chat.title.clone(),
                    snippet: String::new(),
                    picture: chat.picture.clone(),
                    at: 0,
                    group: chat.group,
                    unread: false,
                })
                .or_else(|| {
                    inbox
                        .recent
                        .get(account)
                        .and_then(|items| items.iter().max_by_key(|item| item.at))
                        .cloned()
                });
            last = chosen.map(|item| Entry {
                account: account.to_string(),
                account_name: String::new(),
                item: apply_privacy(item, &prefs),
            });
        }
        let lists = if source == Source::Recent { &inbox.recent } else { &inbox.items };
        for (account, items) in lists {
            // A muted account has no chat heads; the flyout still lists it.
            if heads && config.is_muted(account) {
                continue;
            }
            for item in items {
                if heads
                    && inbox
                        .dismissed
                        .get(&(account.clone(), item.thread.clone()))
                        .is_some_and(|closed| item.at <= *closed)
                {
                    continue;
                }
                all.push(Entry {
                    account: account.clone(),
                    account_name: String::new(),
                    item: apply_privacy(item.clone(), &prefs),
                });
            }
        }
    }
    all.sort_by(|a, b| b.item.at.cmp(&a.item.at).then_with(|| a.item.thread.cmp(&b.item.thread)));
    let mut names: HashMap<String, String> = HashMap::new();
    for entry in &mut all {
        entry.account_name = names
            .entry(entry.account.clone())
            .or_insert_with(|| account_label(app, &entry.account))
            .clone();
    }
    let more = if heads { all.len().saturating_sub(MAX_HEADS) } else { 0 };
    if heads {
        all.truncate(MAX_HEADS);
    } else if source == Source::Recent {
        all.truncate(MAX_RECENT);
    }
    if let Some(entry) = last.as_mut() {
        entry.account_name = account_label(app, &entry.account);
        // It has its own bubble; no second one for the same chat.
        all.retain(|other| !(other.account == entry.account && other.item.thread == entry.item.thread));
    }
    view(all, more, last)
}

/// Checks what a page said about the chat it has open.
fn check_last(mut last: LastChat) -> Result<LastChat, String> {
    if !notifications::routable_thread(&last.thread) || !plain(&last.title, 140) {
        return Err("invalid conversation".into());
    }
    if last.picture.as_deref().is_some_and(|url| !last_picture_ok(url)) {
        last.picture = None;
    }
    Ok(last)
}

/// A picture of a chat: an https address, or the small JPEG the page drew
/// from it (the views cannot always load the address, and a saved one would
/// expire before the next run).
fn last_picture_ok(url: &str) -> bool {
    if let Some(data) = url.strip_prefix("data:image/jpeg;base64,") {
        return plain(url, 40_000)
            && !data.is_empty()
            && data
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b));
    }
    url.starts_with("https://") && plain(url, 500)
}

fn last_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("last-chats.json"))
}

/// Reads the chats each account last had open from the previous run.
pub fn load_last(app: &AppHandle) {
    let Some(text) = last_path(app).and_then(|path| std::fs::read_to_string(path).ok()) else {
        return;
    };
    let Ok(stored) = serde_json::from_str::<HashMap<String, LastChat>>(&text) else {
        return;
    };
    let Some(state) = app.try_state::<Mutex<Inbox>>() else {
        return;
    };
    let Ok(mut inbox) = state.lock() else {
        return;
    };
    for (account, chat) in stored {
        if accounts::valid_id(&account) {
            if let Ok(chat) = check_last(chat) {
                inbox.last.insert(account, chat);
            }
        }
    }
}

fn save_last(app: &AppHandle, last: &HashMap<String, LastChat>) {
    let Some(path) = last_path(app) else {
        return;
    };
    let result = (|| -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(last)?)?;
        std::fs::rename(&tmp, &path)
    })();
    if let Err(error) = result {
        eprintln!("could not save the last chats: {error}");
    }
}

/// A page says which chat it has open now.
pub fn set_last(app: &AppHandle, account: &str, chat: LastChat) -> Result<(), String> {
    let chat = check_last(chat)?;
    {
        let state = app.state::<Mutex<Inbox>>();
        let mut inbox = state.lock().map_err(|_| "inbox unavailable")?;
        if inbox.last.get(account) == Some(&chat) {
            return Ok(());
        }
        inbox.last.insert(account.to_string(), chat);
        save_last(app, &inbox.last);
    }
    changed(app);
    Ok(())
}

/// The account is gone: so is its last chat.
pub fn forget_last(app: &AppHandle, account: &str) {
    if let Some(state) = app.try_state::<Mutex<Inbox>>() {
        if let Ok(mut inbox) = state.lock() {
            if inbox.last.remove(account).is_some() {
                save_last(app, &inbox.last);
            }
        }
    }
}

/// Every unread chat of every account, newest first, under the privacy choices.
pub(crate) fn unread(app: &AppHandle) -> View {
    entries(app, Source::Unread)
}

/// Number of bubbles a window must have room for.
fn head_slots(view: &View) -> usize {
    view.entries.len() + usize::from(view.more > 0) + usize::from(view.launcher)
}

fn heads_height(slots: usize, size: f64) -> f64 {
    let n = slots.max(1) as f64;
    2.0 * HEAD_PADDING + n * size + (n - 1.0) * HEAD_GAP
}

/// Stores a page's list and tells the views.
pub fn update(
    app: &AppHandle,
    account: &str,
    items: Vec<Item>,
    recent: Vec<Item>,
) -> Result<(), String> {
    let mut items = clean(items)?;
    let mut recent = clean(recent)?;
    {
        let state = app.state::<Mutex<Inbox>>();
        let mut inbox = state.lock().map_err(|_| "inbox unavailable")?;
        let previous = inbox.items.get(account).cloned().unwrap_or_default();
        let now = now_ms();
        for item in &mut items {
            if item.at == 0 {
                // A page that cannot tell when the last message came keeps
                // the time it was first seen.
                item.at = previous
                    .iter()
                    .find(|p| p.thread == item.thread)
                    .map_or(now, |p| p.at);
            }
        }
        let previous_recent = inbox.recent.get(account).cloned().unwrap_or_default();
        for item in &mut recent {
            if item.at == 0 {
                item.at = previous_recent
                    .iter()
                    .find(|p| p.thread == item.thread)
                    .map_or(now, |p| p.at);
            }
        }
        if recent.is_empty() {
            inbox.recent.remove(account);
        } else {
            inbox.recent.insert(account.to_string(), recent);
        }
        let threads: HashSet<&str> = items.iter().map(|i| i.thread.as_str()).collect();
        inbox
            .dismissed
            .retain(|(a, t), _| a != account || threads.contains(t.as_str()));
        if items.is_empty() {
            inbox.items.remove(account);
        } else {
            inbox.items.insert(account.to_string(), items);
        }
    }
    changed(app);
    Ok(())
}

/// Forgets an account's chats (its page is gone or signed out).
pub fn clear_account(app: &AppHandle, account: &str) {
    if let Some(state) = app.try_state::<Mutex<Inbox>>() {
        if let Ok(mut inbox) = state.lock() {
            inbox.items.remove(account);
            inbox.recent.remove(account);
            inbox.dismissed.retain(|(a, _), _| a != account);
        }
    }
    changed(app);
}

/// A chat was read: it is no longer listed.
pub fn remove_thread(app: &AppHandle, account: &str, thread: &str) {
    if let Some(state) = app.try_state::<Mutex<Inbox>>() {
        if let Ok(mut inbox) = state.lock() {
            if let Some(items) = inbox.items.get_mut(account) {
                items.retain(|item| item.thread != thread);
            }
            if let Some(items) = inbox.recent.get_mut(account) {
                for item in items.iter_mut().filter(|item| item.thread == thread) {
                    item.unread = false;
                }
            }
            inbox
                .dismissed
                .remove(&(account.to_string(), thread.to_string()));
        }
    }
    changed(app);
}

fn dismiss(app: &AppHandle, account: &str, thread: &str) {
    if let Some(state) = app.try_state::<Mutex<Inbox>>() {
        if let Ok(mut inbox) = state.lock() {
            let at = inbox
                .items
                .get(account)
                .and_then(|items| items.iter().find(|i| i.thread == thread))
                .map(|i| i.at);
            if let Some(at) = at {
                inbox
                    .dismissed
                    .insert((account.to_string(), thread.to_string()), at);
            }
        }
    }
    changed(app);
}

/// Closes every chat head now on the list; a newer message brings one back.
fn dismiss_all(app: &AppHandle) {
    for entry in entries(app, Source::Heads).entries {
        dismiss(app, &entry.account, &entry.item.thread);
    }
    changed(app);
}

/// Pushes the lists to the views that exist and shows or hides the heads.
pub fn changed(app: &AppHandle) {
    let source = flyout_source(&crate::prefs::current(app));
    let _ = app.emit_to(FLYOUT, "inbox-changed", entries(app, source));
    sync_heads(app);
}

/// The main window was closed into chat heads: the bubbles stay up, with one
/// that brings the window back.
pub fn enter_heads_mode(app: &AppHandle) {
    HEADS_MODE.store(true, Ordering::Release);
    sync_heads(app);
}

/// The window is back in front: the bubbles are only for unread chats again.
pub fn heads_mode_off() {
    HEADS_MODE.store(false, Ordering::Release);
}

/// The user closed the chat heads for good: back to the tray when the tray is
/// on (the window stays hidden), otherwise the app ends.
pub fn leave_heads(app: &AppHandle) {
    heads_mode_off();
    dismiss_all(app);
    if desktop::TRAY_AVAILABLE.load(Ordering::Relaxed) && crate::prefs::current(app).close_to_tray {
        return;
    }
    app.exit(0);
}

/// Where a flyout of `size` goes so that it sits against the tray icon at
/// `anchor` (x, y, width, height, physical) inside the monitor `screen`: above
/// the icon when the icon is in the lower half of the screen, below it
/// otherwise, centred on it and kept on the screen.
pub fn flyout_origin(
    anchor: (f64, f64, f64, f64),
    size: (f64, f64),
    screen: (f64, f64, f64, f64),
    margin: f64,
) -> (i32, i32) {
    let (ax, ay, aw, ah) = anchor;
    let (w, h) = size;
    let (sx, sy, sw, sh) = screen;
    let x = (ax + aw / 2.0 - w / 2.0).clamp(sx + margin, (sx + sw - w - margin).max(sx + margin));
    let above = ay + ah / 2.0 > sy + sh / 2.0;
    let y = if above { ay - h - margin } else { ay + ah + margin };
    let y = y.clamp(sy + margin, (sy + sh - h - margin).max(sy + margin));
    (x.round() as i32, y.round() as i32)
}

static FLYOUT_LOCK: Mutex<Option<Instant>> = Mutex::new(None);
static HEADS_LOCK: Mutex<()> = Mutex::new(());
static HEADS_MOVES: AtomicU64 = AtomicU64::new(0);

/// A `bubble` window is the chat heads': no focus (they appear while the user
/// works in another program and must not pull the keyboard away from it), a
/// see-through background and no frame shadow, so only the avatars show.
fn local_window(
    app: &AppHandle,
    label: &str,
    view: &str,
    size: (f64, f64),
    bubble: bool,
) -> tauri::Result<WebviewWindow> {
    let takes_focus = !bubble;
    if let Some(window) = app.get_webview_window(label) {
        return Ok(window);
    }
    WebviewWindowBuilder::new(app, label, WebviewUrl::App(format!("index.html?view={view}").into()))
        .title("Mewsenger")
        .focused(takes_focus)
        .focusable(takes_focus)
        .transparent(bubble)
        .shadow(!bubble)
        .inner_size(size.0, size.1)
        .decorations(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .on_navigation(shell::local_asset_url)
        .build()
}

/// The tray icon was clicked: shows the flyout beside it, or hides it.
/// `anchor` is the icon's rectangle in physical pixels.
pub fn toggle_flyout(app: &AppHandle, anchor: (f64, f64, f64, f64)) {
    let app = app.clone();
    // WebView2 creation from an event callback can block the event loop.
    std::thread::spawn(move || {
        let Ok(mut hidden_at) = FLYOUT_LOCK.lock() else {
            return;
        };
        if let Some(window) = app.get_webview_window(FLYOUT) {
            if window.is_visible().unwrap_or(false) {
                let _ = window.hide();
                *hidden_at = Some(Instant::now());
                return;
            }
        }
        if hidden_at.is_some_and(|at| at.elapsed() < FLYOUT_REOPEN_GUARD) {
            return;
        }
        let window = match local_window(&app, FLYOUT, "flyout", (FLYOUT_WIDTH, FLYOUT_HEIGHT), false) {
            Ok(window) => window,
            Err(error) => {
                eprintln!("could not open the flyout: {error}");
                return;
            }
        };
        let scale = window.scale_factor().unwrap_or(1.0);
        let size = (FLYOUT_WIDTH * scale, FLYOUT_HEIGHT * scale);
        let screen = app
            .monitor_from_point(anchor.0, anchor.1)
            .ok()
            .flatten()
            .map(|m| {
                (
                    f64::from(m.position().x),
                    f64::from(m.position().y),
                    f64::from(m.size().width),
                    f64::from(m.size().height),
                )
            })
            .unwrap_or((0.0, 0.0, f64::MAX / 4.0, f64::MAX / 4.0));
        let (x, y) = flyout_origin(anchor, size, screen, FLYOUT_MARGIN * scale);
        let _ = window.set_position(PhysicalPosition::new(x, y));
        let source = flyout_source(&crate::prefs::current(&app));
        let _ = app.emit_to(FLYOUT, "inbox-changed", entries(&app, source));
        let _ = window.show();
        let _ = window.set_focus();
    });
}

pub fn hide_flyout(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(FLYOUT) {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
            if let Ok(mut hidden_at) = FLYOUT_LOCK.lock() {
                *hidden_at = Some(Instant::now());
            }
            destroy_flyout_later(app);
        }
    }
}

/// A flyout nobody opened again for a while gives its web process back.
fn destroy_flyout_later(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(FLYOUT_KEEP);
        let Ok(hidden_at) = FLYOUT_LOCK.lock() else {
            return;
        };
        // Shown again since, or hidden again later (that hide has its own timer).
        if hidden_at.is_none_or(|at| at.elapsed() < FLYOUT_KEEP) {
            return;
        }
        if let Some(window) = app.get_webview_window(FLYOUT) {
            if !window.is_visible().unwrap_or(false) {
                let _ = window.destroy();
            }
        }
    });
}

/// The flyout lost focus: closes it like a menu.
pub fn flyout_blurred(app: &AppHandle) {
    hide_flyout(app);
}

/// Whether the chat heads should be on screen now: the main window is not in
/// front, and either there are unread chats and the user wants heads, or the
/// window was closed into heads.
fn heads_wanted(app: &AppHandle, view: &View) -> bool {
    if desktop::main_active(app) {
        heads_mode_off();
        return false;
    }
    (crate::prefs::current(app).chat_heads && !view.entries.is_empty())
        || HEADS_MODE.load(Ordering::Acquire)
}

/// Shows, resizes or hides the chat heads to match the lists and the main window.
pub fn sync_heads(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let Ok(_guard) = HEADS_LOCK.lock() else {
            return;
        };
        let mut view = entries(&app, Source::Heads);
        if !heads_wanted(&app, &view) {
            // Destroyed, not hidden: a hidden window keeps a web process alive.
            if let Some(window) = app.get_webview_window(HEADS) {
                let _ = window.destroy();
            }
            return;
        }
        // The wanted check may have ended the mode; the launcher follows it.
        view.launcher = HEADS_MODE.load(Ordering::Acquire);
        let size = f64::from(view.size);
        let width = heads_width(size);
        let height = heads_height(head_slots(&view), size);
        let window = match local_window(&app, HEADS, "heads", (width, height), true) {
            Ok(window) => window,
            Err(error) => {
                eprintln!("could not open the chat heads: {error}");
                return;
            }
        };
        let first_show = !window.is_visible().unwrap_or(false);
        let _ = window.set_size(LogicalSize::new(width, height));
        // A taller stack must not run off the bottom of the screen.
        if !first_show {
            dock_heads(&app, &window, false);
        }
        if first_show {
            place_heads(&app, &window, width, height);
            let _ = app.emit_to(HEADS, "inbox-changed", view.clone());
            let _ = window.show();
        } else {
            let _ = app.emit_to(HEADS, "inbox-changed", view.clone());
        }
    });
}

/// Puts the heads where the user left them, or at the right edge of the
/// primary screen when there is no (visible) saved place.
fn place_heads(app: &AppHandle, window: &WebviewWindow, width: f64, height: f64) {
    let scale = window.scale_factor().unwrap_or(1.0);
    let saved = crate::prefs::current(app).heads_pos.filter(|(x, y)| {
        app.monitor_from_point(f64::from(*x), f64::from(*y))
            .ok()
            .flatten()
            .is_some()
    });
    let (x, y) = saved.unwrap_or_else(|| {
        let monitor = app.primary_monitor().ok().flatten();
        monitor.map_or((100, 100), |m| {
            let screen_width = f64::from(m.size().width);
            let screen_height = f64::from(m.size().height);
            (
                m.position().x + (screen_width - width * scale) as i32,
                m.position().y + ((screen_height - height * scale) / 3.0) as i32,
            )
        })
    });
    let _ = window.set_position(PhysicalPosition::new(x, y));
    // Wherever it was left, it opens against a side and inside the screen.
    dock_heads(app, window, false);
}

/// Where a window of `size` (width, height) at `pos` rests on `area` (x, y,
/// width, height): against the nearer side, and no higher or lower than the
/// area. It never leaves the area, however it was dropped.
pub fn dock(pos: (i32, i32), size: (i32, i32), area: (i32, i32, i32, i32)) -> (i32, i32) {
    let (ax, ay, aw, ah) = area;
    let (w, h) = size;
    let left = pos.0 + w / 2 < ax + aw / 2;
    let x = if left { ax } else { (ax + aw - w).max(ax) };
    let y = pos.1.clamp(ay, (ay + ah - h).max(ay));
    (x, y)
}

/// The screen area (without the taskbar) the window mostly lies on; the
/// primary screen when it lies on none.
fn work_area_of(app: &AppHandle, pos: (i32, i32), size: (i32, i32)) -> Option<(i32, i32, i32, i32)> {
    let centre = (f64::from(pos.0 + size.0 / 2), f64::from(pos.1 + size.1 / 2));
    let monitor = app
        .monitor_from_point(centre.0, centre.1)
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten())?;
    let area = monitor.work_area();
    Some((
        area.position.x,
        area.position.y,
        i32::try_from(area.size.width).ok()?,
        i32::try_from(area.size.height).ok()?,
    ))
}

/// Set while the window glides to its edge, so that its own moves are not
/// taken for the user dragging it.
static DOCKING: AtomicBool = AtomicBool::new(false);

/// Puts the heads window against the nearer screen side, inside the screen;
/// glides there when `animate`, jumps otherwise.
fn dock_heads(app: &AppHandle, window: &WebviewWindow, animate: bool) {
    let (Ok(pos), Ok(size)) = (window.outer_position(), window.outer_size()) else {
        return;
    };
    let (Ok(w), Ok(h)) = (i32::try_from(size.width), i32::try_from(size.height)) else {
        return;
    };
    let from = (pos.x, pos.y);
    let Some(area) = work_area_of(app, from, (w, h)) else {
        return;
    };
    let to = dock(from, (w, h), area);
    if to == from {
        return;
    }
    if !animate {
        let _ = window.set_position(PhysicalPosition::new(to.0, to.1));
        return;
    }
    DOCKING.store(true, Ordering::Release);
    for step in 1..=DOCK_STEPS {
        let t = f64::from(step) / f64::from(DOCK_STEPS);
        let eased = 1.0 - (1.0 - t).powi(3);
        let x = from.0 + (f64::from(to.0 - from.0) * eased).round() as i32;
        let y = from.1 + (f64::from(to.1 - from.1) * eased).round() as i32;
        let _ = window.set_position(PhysicalPosition::new(x, y));
        std::thread::sleep(DOCK_STEP);
    }
    let _ = window.set_position(PhysicalPosition::new(to.0, to.1));
    DOCKING.store(false, Ordering::Release);
}

/// The heads window moved (dragged, or placed): once it stops it glides to
/// the nearer screen side, and its place is remembered.
pub fn heads_moved(app: &AppHandle, _position: PhysicalPosition<i32>) {
    if DOCKING.load(Ordering::Acquire) {
        return;
    }
    let generation = HEADS_MOVES.fetch_add(1, Ordering::AcqRel) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(HEADS_SETTLE);
        if HEADS_MOVES.load(Ordering::Acquire) != generation {
            return;
        }
        let Some(window) = app.get_webview_window(HEADS) else {
            return;
        };
        dock_heads(&app, &window, true);
        let Ok(rest) = window.outer_position() else {
            return;
        };
        let place = (rest.x, rest.y);
        if crate::prefs::current(&app).heads_pos != Some(place) {
            if let Err(error) = crate::prefs::set_heads_pos(&app, place) {
                eprintln!("could not save the chat heads place: {error}");
            }
        }
    });
}

fn views(webview: &tauri::Webview, kinds: &[LocalKind]) -> Result<LocalKind, String> {
    if !shell::local_webview(webview, kinds) {
        return Err("local view required".into());
    }
    shell::local_kind(webview.label()).ok_or_else(|| "local view required".into())
}

#[tauri::command]
pub fn list_inbox(webview: tauri::Webview, app: AppHandle) -> Result<View, String> {
    let kind = views(&webview, &[LocalKind::Flyout, LocalKind::Heads])?;
    let source = if kind == LocalKind::Heads {
        Source::Heads
    } else {
        flyout_source(&crate::prefs::current(&app))
    };
    Ok(entries(&app, source))
}

/// Shows a chat from the flyout or a head.
#[tauri::command]
pub fn open_thread(
    webview: tauri::Webview,
    app: AppHandle,
    account: String,
    thread: String,
) -> Result<(), String> {
    views(&webview, &[LocalKind::Flyout, LocalKind::Heads])?;
    desktop::open_thread(&app, &account, &thread)?;
    dismiss(&app, &account, &thread);
    hide_flyout(&app);
    Ok(())
}

#[tauri::command]
pub fn dismiss_head(
    webview: tauri::Webview,
    app: AppHandle,
    account: String,
    thread: String,
) -> Result<(), String> {
    views(&webview, &[LocalKind::Heads])?;
    dismiss(&app, &account, &thread);
    Ok(())
}

/// The flyout's footer: "open" brings the main window up, "settings" opens Settings.
#[tauri::command]
pub fn flyout_action(webview: tauri::Webview, app: AppHandle, action: String) -> Result<(), String> {
    views(&webview, &[LocalKind::Flyout, LocalKind::Heads])?;
    hide_flyout(&app);
    match action.as_str() {
        "open" => desktop::show_main(&app),
        "settings" => shell::open_settings(&app),
        "leave" => leave_heads(&app),
        "close" => {}
        _ => return Err("unknown action".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(thread: &str) -> Item {
        Item {
            thread: thread.into(),
            title: "Minh Anh".into(),
            snippet: "Tối nay đi ăn không?".into(),
            picture: Some("https://scontent.xx.fbcdn.net/p.jpg".into()),
            at: 5,
            group: false,
            unread: true,
        }
    }

    #[test]
    fn a_page_cannot_send_unbounded_or_unsafe_lists() {
        assert!(clean(vec![item("1"), item("2")]).is_ok());
        assert!(clean((0..21).map(|i| item(&i.to_string())).collect()).is_err());
        assert!(clean(vec![item("1"), item("1")]).is_err());
        assert!(clean(vec![item("../x")]).is_err());
        let mut long = item("1");
        long.snippet = "a".repeat(301);
        assert!(clean(vec![long]).is_err());
        let mut control = item("1");
        control.title = "a\u{7}b".into();
        assert!(clean(vec![control]).is_err());
    }

    #[test]
    fn only_https_pictures_are_kept() {
        let mut plain = item("1");
        plain.picture = Some("http://example.com/p.jpg".into());
        let mut script = item("2");
        script.picture = Some("javascript:alert(1)".into());
        let cleaned = clean(vec![plain, script, item("3")]).unwrap();
        assert_eq!(cleaned[0].picture, None);
        assert_eq!(cleaned[1].picture, None);
        assert!(cleaned[2].picture.is_some());
    }

    #[test]
    fn privacy_choices_hide_what_a_view_could_show() {
        let open = Prefs::default();
        assert_eq!(apply_privacy(item("1"), &open), item("1"));

        let mut no_preview = Prefs::default();
        no_preview.notification_preview = false;
        let shown = apply_privacy(item("1"), &no_preview);
        assert_eq!(shown.snippet, "");
        assert_eq!(shown.title, "Minh Anh");

        let mut no_avatars = Prefs::default();
        no_avatars.hide_avatars = true;
        assert_eq!(apply_privacy(item("1"), &no_avatars).picture, None);

        let mut redact = Prefs::default();
        redact.redact_mode = true;
        let hidden = apply_privacy(item("1"), &redact);
        assert_eq!((hidden.title.as_str(), hidden.snippet.as_str(), hidden.picture), ("•••", "", None));
    }

    #[test]
    fn flyout_sits_against_the_tray_icon_and_stays_on_screen() {
        let screen = (0.0, 0.0, 1920.0, 1080.0);
        // Icon in the bottom-right corner: the flyout opens above it.
        let (x, y) = flyout_origin((1800.0, 1040.0, 24.0, 40.0), (340.0, 440.0), screen, 8.0);
        assert_eq!(x, 1920 - 340 - 8);
        assert_eq!(y, 1040 - 440 - 8);
        // Icon in the middle of a bottom taskbar: centred on it.
        let (x, _) = flyout_origin((960.0, 1040.0, 24.0, 40.0), (340.0, 440.0), screen, 8.0);
        assert_eq!(x, 960 + 12 - 170);
        // A taskbar at the top: the flyout opens below the icon.
        let (_, y) = flyout_origin((960.0, 0.0, 24.0, 40.0), (340.0, 440.0), screen, 8.0);
        assert_eq!(y, 48);
    }

    #[test]
    fn heads_window_has_room_for_every_bubble() {
        assert_eq!(heads_height(1, 56.0), 2.0 * HEAD_PADDING + 56.0);
        assert_eq!(
            heads_height(3, 64.0),
            2.0 * HEAD_PADDING + 3.0 * 64.0 + 2.0 * HEAD_GAP
        );
        assert!(heads_width(64.0) > heads_width(48.0));
        let view = View {
            entries: vec![
                Entry { account: "a1".into(), account_name: String::new(), item: item("1") };
                MAX_HEADS
            ],
            more: 4,
            size: 56,
            mode: FlyoutMode::Unread,
            launcher: true,
            last: None,
            ring: Ring::default(),
        };
        // The bubbles, the "+N" bubble and the one that brings the window back.
        assert_eq!(head_slots(&view), MAX_HEADS + 2);
    }

    #[test]
    fn a_page_that_only_sends_unread_chats_still_parses() {
        let item: Item = serde_json::from_str(
            r#"{"thread":"1","title":"A","snippet":"","picture":null,"at":1,"group":false}"#,
        )
        .unwrap();
        assert!(item.unread, "the unread list needs no flag of its own");
        let read: Item = serde_json::from_str(
            r#"{"thread":"1","title":"A","snippet":"","picture":null,"at":1,"group":false,"unread":false}"#,
        )
        .unwrap();
        assert!(!read.unread);
    }

    #[test]
    fn a_list_keeps_the_pages_small_jpeg_but_not_other_data() {
        let mut drawn = item("1");
        drawn.picture = Some("data:image/jpeg;base64,/9j/4AAQSkZJRg==".into());
        let mut svg = item("2");
        svg.picture = Some("data:image/svg+xml;base64,PHN2Zz4=".into());
        let mut huge = item("3");
        huge.picture = Some(format!("data:image/jpeg;base64,{}", "A".repeat(40_000)));
        let cleaned = clean(vec![drawn, svg, huge]).unwrap();
        assert!(cleaned[0].picture.is_some());
        assert_eq!(cleaned[1].picture, None);
        assert_eq!(cleaned[2].picture, None, "a picture beyond the size limit is dropped");
    }

    #[test]
    fn the_last_chat_is_checked_and_survives_a_round_trip() {
        let chat = LastChat {
            thread: "123".into(),
            title: "Team".into(),
            picture: Some("http://insecure/p.jpg".into()),
            group: true,
        };
        let checked = check_last(chat.clone()).unwrap();
        assert_eq!(checked.picture, None, "only https pictures are kept");
        let drawn = LastChat {
            picture: Some("data:image/jpeg;base64,/9j/4AAQSkZJRg==".into()),
            ..chat.clone()
        };
        assert!(check_last(drawn).unwrap().picture.is_some(), "the page's small JPEG is kept");
        let script = LastChat {
            picture: Some("data:image/svg+xml;base64,PHN2Zz4=".into()),
            ..chat.clone()
        };
        assert_eq!(check_last(script).unwrap().picture, None);
        let quote = LastChat {
            picture: Some("data:image/jpeg;base64,abc\"onload=1".into()),
            ..chat.clone()
        };
        assert_eq!(check_last(quote).unwrap().picture, None);
        assert!(check_last(LastChat { thread: "../x".into(), ..chat.clone() }).is_err());
        assert!(check_last(LastChat { title: "a\u{7}".into(), ..chat }).is_err());
        let stored: HashMap<String, LastChat> = HashMap::from([("a1".to_string(), checked)]);
        let back: HashMap<String, LastChat> =
            serde_json::from_str(&serde_json::to_string(&stored).unwrap()).unwrap();
        assert_eq!(back, stored);
    }

    #[test]
    fn the_heads_rest_against_the_nearer_side_and_never_leave_the_screen() {
        let area = (0, 0, 1920, 1040);
        let size = (68, 200);
        // Dropped on the left half: against the left edge, same height.
        assert_eq!(dock((500, 300), size, area), (0, 300));
        // On the right half: flush with the right edge.
        assert_eq!(dock((1200, 300), size, area), (1920 - 68, 300));
        // Dropped half off the top, the bottom or either side: pulled back in.
        assert_eq!(dock((-40, -90), size, area), (0, 0));
        assert_eq!(dock((1900, 1000), size, area), (1920 - 68, 1040 - 200));
        // A second screen to the right with its own offset.
        let second = (1920, 100, 1280, 720);
        assert_eq!(dock((2100, 50), size, second), (1920, 100));
        assert_eq!(dock((3000, 700), size, second), (1920 + 1280 - 68, 720 + 100 - 200));
        // A window taller than the area is held at the top rather than leaving it upward.
        assert_eq!(dock((0, 50), (68, 900), (0, 0, 1920, 600)), (0, 0));
    }

    #[test]
    fn the_flyout_lists_what_the_setting_says() {
        let mut prefs = Prefs::default();
        assert_eq!(flyout_source(&prefs), Source::Unread);
        prefs.flyout_mode = FlyoutMode::Recent;
        assert_eq!(flyout_source(&prefs), Source::Recent);
    }
}
