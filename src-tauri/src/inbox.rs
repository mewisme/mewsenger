//! The unread chats Messenger pages report, and the floating chat heads that
//! list them. The pages send a bounded list (see inject/55-inbox.js); this
//! module validates it, applies the privacy choices, and tells the heads.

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

use crate::prefs::{HeadsBubble, Prefs, Ring};
use crate::shell::LocalKind;
use crate::{accounts, desktop, notifications, shell};

pub const HEADS: &str = "heads";

const MAX_ITEMS: usize = 20;
/// Bubbles drawn at once; the rest is one "+N" bubble.
const MAX_HEADS: usize = 6;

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
/// How long the window takes to glide to its edge.
const GLIDE: Duration = Duration::from_millis(160);

fn yes() -> bool {
    true
}

/// Who wrote the newest unread message of a group.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct Sender {
    pub name: String,
    pub picture: Option<String>,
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
    /// Messages from others after the read mark; None where the page cannot count.
    #[serde(default)]
    pub unread_count: Option<u32>,
    /// For a group, who wrote the newest unread message.
    #[serde(default)]
    pub sender: Option<Sender>,
}

/// What a list holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Source {
    /// Every unread chat.
    Unread,
    /// Unread chats as chat heads: closed heads and muted accounts left out.
    Heads,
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
    /// Accounts whose list has been reported at least once: what the first
    /// list holds is not news.
    seen: HashSet<String>,
    /// The chat whose newest message is shown beside its head (account, thread).
    peek: Option<(String, String)>,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
}

/// Where the bubble with a new message sits in the heads window, in logical pixels.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PeekView {
    pub account: String,
    pub thread: String,
    /// Top of the bubble. Its width is 0 when there is no bubble, only the
    /// sender's picture on the head.
    pub top: f64,
    pub width: f64,
    /// The side of the window the bubble is on.
    pub side: Side,
}

const BUBBLE_MIN: f64 = 160.0;
const BUBBLE_MAX: f64 = 360.0;
/// Room kept between the bubble and the far edge of the screen.
const BUBBLE_MARGIN: f64 = 24.0;
/// Space between the column of heads and the bubble.
const BUBBLE_GAP: f64 = 8.0;
/// Five lines of text and its padding.
const BUBBLE_HEIGHT: f64 = 110.0;

/// Width of the bubble for a screen `area_width` wide and a column
/// `column_width` wide, all in logical pixels.
fn bubble_width(area_width: f64, column_width: f64) -> f64 {
    (area_width - column_width - BUBBLE_MARGIN - BUBBLE_GAP).clamp(BUBBLE_MIN, BUBBLE_MAX)
}

/// Top of the head at `index` (the launcher counts as the first).
fn head_top(index: usize, size: f64) -> f64 {
    HEAD_PADDING + index as f64 * (size + HEAD_GAP)
}

/// Height the window needs to hold a bubble beside a column of `column_height`.
fn peek_height(column_height: f64) -> f64 {
    column_height.max(BUBBLE_HEIGHT + 2.0 * HEAD_PADDING)
}

/// Where the bubble starts: level with its head, pulled up when it would pass
/// the bottom of a window `height` tall.
fn bubble_top(head_top: f64, height: f64) -> f64 {
    head_top
        .min(height - HEAD_PADDING - BUBBLE_HEIGHT)
        .max(HEAD_PADDING)
}

/// The chat that just got a message: the newest of those that are new or have
/// a later message than before. None for the first list of an account.
fn newest_arrival<'a>(previous: Option<&[Item]>, next: &'a [Item]) -> Option<&'a Item> {
    let previous = previous?;
    next.iter()
        .filter(|item| {
            previous
                .iter()
                .find(|p| p.thread == item.thread)
                .is_none_or(|p| item.at > p.at)
        })
        .max_by_key(|item| item.at)
}

fn clear_peek(inbox: &mut Inbox, account: &str, thread: &str) {
    if inbox
        .peek
        .as_ref()
        .is_some_and(|(a, t)| a == account && t == thread)
    {
        inbox.peek = None;
    }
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
    /// The chat heads carry a bubble that brings the window back.
    pub launcher: bool,
    /// What that bubble shows: the chat last open in the account last shown.
    /// None draws the app icon.
    pub last: Option<Entry>,
    pub ring: Ring,
    /// The colours of the count on a head: Windows' accent and the digits on it.
    pub badge: crate::accent::Badge,
    pub bubble: HeadsBubble,
    /// The chat whose new message is shown beside its head.
    pub peek: Option<PeekView>,
    /// The chat open in the panel (account, thread).
    pub panel: Option<(String, String)>,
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
        if item
            .picture
            .as_deref()
            .is_some_and(|url| !last_picture_ok(url))
        {
            item.picture = None;
        }
        if item
            .sender
            .as_ref()
            .is_some_and(|sender| sender.name.trim().is_empty() || !plain(&sender.name, 140))
        {
            item.sender = None;
        }
        if let Some(sender) = item.sender.as_mut() {
            if sender
                .picture
                .as_deref()
                .is_some_and(|url| !last_picture_ok(url))
            {
                sender.picture = None;
            }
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
        // The sender's name is part of the message preview.
        item.sender = None;
    }
    if prefs.hide_avatars || prefs.redact_mode {
        item.picture = None;
        if let Some(sender) = item.sender.as_mut() {
            sender.picture = None;
        }
    }
    if prefs.redact_mode {
        item.title = "•••".into();
        item.sender = None;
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
        launcher,
        last,
        ring: prefs.heads_ring,
        badge: crate::accent::badge(),
        bubble: prefs.heads_bubble,
        peek: None,
        panel: crate::panel::open_chat(),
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
                    unread_count: None,
                    sender: None,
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
        for (account, items) in &inbox.items {
            // A muted account has no chat heads.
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
    all.sort_by(|a, b| {
        b.item
            .at
            .cmp(&a.item.at)
            .then_with(|| a.item.thread.cmp(&b.item.thread))
    });
    let mut names: HashMap<String, String> = HashMap::new();
    for entry in &mut all {
        entry.account_name = names
            .entry(entry.account.clone())
            .or_insert_with(|| account_label(app, &entry.account))
            .clone();
    }
    if heads {
        // The chat in the panel keeps its head, read or not.
        if let Some((account, thread)) = crate::panel::open_chat() {
            if !all
                .iter()
                .any(|e| e.account == account && e.item.thread == thread)
            {
                if let Some(item) = open_item(app, &account, &thread) {
                    all.insert(
                        0,
                        Entry {
                            account_name: account_label(app, &account),
                            account,
                            item: apply_privacy(item, &prefs),
                        },
                    );
                }
            }
        }
    }
    let more = if heads {
        all.len().saturating_sub(MAX_HEADS)
    } else {
        0
    };
    if heads {
        all.truncate(MAX_HEADS);
    }
    // The bubble that brings the window back is only there while no unread
    // chat has a head: with unread chats the heads are those chats.
    if !all.is_empty() {
        last = None;
    }
    if let Some(entry) = last.as_mut() {
        entry.account_name = account_label(app, &entry.account);
    }
    let mut shown = view(all, more, last);
    shown.launcher = shown.launcher && shown.entries.is_empty() && shown.more == 0;
    shown
}

/// The chat as the lists know it, read or not; for the head of the chat open
/// in the panel.
fn open_item(app: &AppHandle, account: &str, thread: &str) -> Option<Item> {
    let state = app.try_state::<Mutex<Inbox>>()?;
    let inbox = state.lock().ok()?;
    let find = |items: Option<&Vec<Item>>| items?.iter().find(|i| i.thread == thread).cloned();
    find(inbox.items.get(account))
        .or_else(|| find(inbox.recent.get(account)))
        .or_else(|| {
            let chat = inbox.last.get(account).filter(|c| c.thread == thread)?;
            Some(Item {
                thread: chat.thread.clone(),
                title: chat.title.clone(),
                snippet: String::new(),
                picture: chat.picture.clone(),
                at: 0,
                group: chat.group,
                unread: false,
                unread_count: None,
                sender: None,
            })
        })
        .map(|mut item| {
            item.unread = false;
            item
        })
}

/// The name of a chat, for the panel's bar.
pub(crate) fn chat_title(app: &AppHandle, account: &str, thread: &str) -> Option<String> {
    open_item(app, account, thread)
        .map(|item| item.title)
        .filter(|title| !title.trim().is_empty())
}

/// Checks what a page said about the chat it has open.
fn check_last(mut last: LastChat) -> Result<LastChat, String> {
    if !notifications::routable_thread(&last.thread) || !plain(&last.title, 140) {
        return Err("invalid conversation".into());
    }
    if last
        .picture
        .as_deref()
        .is_some_and(|url| !last_picture_ok(url))
    {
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
    url.starts_with("https://") && plain(url, usize::MAX)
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
        log::warn!("could not save the last chats: {error}");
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
        inbox.last.insert(account.to_string(), chat.clone());
        save_last(app, &inbox.last);
    }
    // Chosen from the chat list inside the panel: the panel's head follows.
    crate::panel::follow(app, account, &chat.thread, &chat.title);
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
    let away = !desktop::main_active(app);
    {
        let state = app.state::<Mutex<Inbox>>();
        let mut inbox = state.lock().map_err(|_| "inbox unavailable")?;
        let first = inbox.seen.insert(account.to_string());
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
        if away {
            let arrival = newest_arrival((!first).then_some(previous.as_slice()), &items)
                .map(|item| item.thread.clone());
            if let Some(thread) = arrival {
                inbox.peek = Some((account.to_string(), thread));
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
            if inbox.peek.as_ref().is_some_and(|(a, _)| a == account) {
                inbox.peek = None;
            }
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
            clear_peek(&mut inbox, account, thread);
        }
    }
    changed(app);
}

pub fn dismiss(app: &AppHandle, account: &str, thread: &str) {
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
            clear_peek(&mut inbox, account, thread);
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

/// Shows, resizes or hides the heads to match the lists.
pub fn changed(app: &AppHandle) {
    crate::mcp::publish(crate::mcp::Event::Unread);
    sync_heads(app);
}

/// The main window was closed into chat heads: the bubbles stay up, with one
/// that brings the window back.
pub fn enter_heads_mode(app: &AppHandle) {
    log::info!("chat heads mode on");
    HEADS_MODE.store(true, Ordering::Release);
    crate::resume::remember(app, crate::resume::Last::Heads);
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

static HEADS_LOCK: Mutex<()> = Mutex::new(());
static HEADS_MOVES: AtomicU64 = AtomicU64::new(0);

/// The chat heads' window: no focus (they appear while the user works in
/// another program and must not pull the keyboard away from it), a
/// see-through background and no frame shadow, so only the avatars show.
fn local_window(
    app: &AppHandle,
    label: &str,
    view: &str,
    size: (f64, f64),
) -> tauri::Result<WebviewWindow> {
    if let Some(window) = app.get_webview_window(label) {
        return Ok(window);
    }
    WebviewWindowBuilder::new(
        app,
        label,
        WebviewUrl::App(format!("index.html?view={view}").into()),
    )
    .title("Mewsenger")
    .focused(false)
    .focusable(false)
    .transparent(true)
    .shadow(false)
    .inner_size(size.0, size.1)
    .decorations(false)
    .resizable(false)
    .skip_taskbar(true)
    .always_on_top(true)
    .visible(false)
    .on_navigation(shell::local_asset_url)
    .build()
}

/// Whether the chat heads should be on screen now: the main window is not in
/// front, and either there are unread chats and the user wants heads, or the
/// window was closed into heads.
fn heads_wanted(app: &AppHandle, view: &View) -> bool {
    if crate::panel::is_open() {
        return true;
    }
    if desktop::main_active(app) {
        heads_mode_off();
        return false;
    }
    (crate::prefs::current(app).chat_heads && !view.entries.is_empty())
        || HEADS_MODE.load(Ordering::Acquire)
}

/// How far the window reaches to the left of the column of heads (physical
/// pixels) while a bubble makes it wider; None while it is only the column.
static EXTENT: Mutex<Option<i32>> = Mutex::new(None);
/// The list the heads last got, for a view that opens after it was sent.
static LAST_VIEW: Mutex<Option<View>> = Mutex::new(None);

fn set_extent(left: Option<i32>) {
    if let Ok(mut extent) = EXTENT.lock() {
        *extent = left;
    }
}

fn extent() -> Option<i32> {
    EXTENT.lock().ok().and_then(|extent| *extent)
}

/// Moves and resizes the window in one step (physical pixels), so it never
/// shows a frame at the new size in the old place.
fn set_bounds(window: &WebviewWindow, (x, y, w, h): (i32, i32, i32, i32)) {
    ignore_moves_for(Duration::from_millis(150));
    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER,
        };
        // SAFETY: the handle belongs to a live window of this app.
        let moved = unsafe {
            SetWindowPos(
                hwnd.0 as _,
                std::ptr::null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        if moved != 0 {
            return;
        }
    }
    let _ = window.set_size(tauri::PhysicalSize::new(w.max(1) as u32, h.max(1) as u32));
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

/// Where the column of heads is and where one head starts, in physical pixels,
/// for placing the panel.
pub(crate) struct HeadSpot {
    /// The column (x, y, width, height).
    pub column: (i32, i32, i32, i32),
    pub head_top: i32,
    /// The screen area (x, y, width, height) the column is on.
    pub area: (i32, i32, i32, i32),
}

pub(crate) fn head_spot(app: &AppHandle, account: &str, thread: &str) -> Option<HeadSpot> {
    let window = app.get_webview_window(HEADS)?;
    let scale = window.scale_factor().ok()?;
    let pos = window.outer_position().ok()?;
    let view = LAST_VIEW.lock().ok()?.clone()?;
    let size = f64::from(view.size);
    let width = px(heads_width(size), scale);
    let height = px(heads_height(head_slots(&view), size), scale);
    let column = (pos.x + extent().unwrap_or(0), pos.y, width, height);
    let index = view
        .entries
        .iter()
        .position(|e| e.account == account && e.item.thread == thread)
        .map_or(0, |i| i + usize::from(view.launcher));
    let area = work_area_of(app, (column.0, column.1), (width, height))?;
    Some(HeadSpot {
        column,
        head_top: column.1 + px(head_top(index, size), scale),
        area,
    })
}

/// Where the column of heads is now (physical pixels), wherever the window reaches.
pub(crate) fn column_position(app: &AppHandle) -> Option<(i32, i32)> {
    let pos = app.get_webview_window(HEADS)?.outer_position().ok()?;
    Some((pos.x + extent().unwrap_or(0), pos.y))
}

/// The chat's head is opened: its bubble has done its job.
pub(crate) fn end_peek_for(app: &AppHandle, account: &str, thread: &str) {
    if let Some(state) = app.try_state::<Mutex<Inbox>>() {
        if let Ok(mut inbox) = state.lock() {
            clear_peek(&mut inbox, account, thread);
        }
    }
}

/// Shows, resizes or hides the chat heads to match the lists and the main window.
pub fn sync_heads(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || sync_heads_now(&app));
}

fn current_peek(app: &AppHandle) -> Option<(String, String)> {
    let state = app.try_state::<Mutex<Inbox>>()?;
    let inbox = state.lock().ok()?;
    inbox.peek.clone()
}

fn forget_peek(app: &AppHandle) {
    if let Some(state) = app.try_state::<Mutex<Inbox>>() {
        if let Ok(mut inbox) = state.lock() {
            inbox.peek = None;
        }
    }
}

fn px(logical: f64, scale: f64) -> i32 {
    (logical * scale).round() as i32
}

fn sync_heads_now(app: &AppHandle) {
    let Ok(_guard) = HEADS_LOCK.lock() else {
        return;
    };
    let mut view = entries(app, Source::Heads);
    if !heads_wanted(app, &view) {
        // Destroyed, not hidden: a hidden window keeps a web process alive.
        crate::panel::close(app);
        if let Some(window) = app.get_webview_window(HEADS) {
            let _ = window.destroy();
        }
        set_extent(None);
        if let Ok(mut last) = LAST_VIEW.lock() {
            *last = None;
        }
        forget_peek(app);
        return;
    }
    // The wanted check may have ended the mode; the launcher follows it.
    view.launcher = HEADS_MODE.load(Ordering::Acquire) && view.entries.is_empty() && view.more == 0;
    let size = f64::from(view.size);
    let width = heads_width(size);
    let height = heads_height(head_slots(&view), size);
    let window = match local_window(app, HEADS, "heads", (width, height)) {
        Ok(window) => window,
        Err(error) => {
            log::warn!("could not open the chat heads: {error}");
            return;
        }
    };
    let first_show = !window.is_visible().unwrap_or(false);
    let scale = window.scale_factor().unwrap_or(1.0);
    let narrow = (px(width, scale), px(height, scale));
    if first_show {
        set_extent(None);
        let _ = window.set_size(LogicalSize::new(width, height));
        place_heads(app, &window, width, height);
    } else if extent().is_none() {
        let _ = window.set_size(LogicalSize::new(width, height));
        // A taller stack must not run off the bottom of the screen.
        dock_heads(app, &window, false);
    }
    // The column of heads, wherever the window now reaches.
    let column = window
        .outer_position()
        .map(|pos| (pos.x + extent().unwrap_or(0), pos.y))
        .unwrap_or((0, 0));

    let peek = current_peek(app).and_then(|(account, thread)| {
        let index = view
            .entries
            .iter()
            .position(|e| e.account == account && e.item.thread == thread)?;
        Some((index, account, thread))
    });
    if peek.is_none() {
        forget_peek(app);
    }
    let mut target = None;
    if let Some((index, account, thread)) = peek {
        let top = head_top(index + usize::from(view.launcher), size);
        let wants_bubble =
            view.bubble != HeadsBubble::Off && !view.entries[index].item.snippet.is_empty();
        let mut shown = PeekView {
            account,
            thread,
            top,
            width: 0.0,
            side: Side::Left,
        };
        if wants_bubble {
            if let Some(area) = work_area_of(app, column, narrow) {
                let side = if column.0 + narrow.0 >= area.0 + area.2 - 1 {
                    Side::Right
                } else {
                    Side::Left
                };
                let bubble = bubble_width(f64::from(area.2) / scale, width);
                let total_h = peek_height(height);
                let reach = px(BUBBLE_GAP + bubble, scale);
                let left = if side == Side::Right { reach } else { 0 };
                target = Some((
                    left,
                    (
                        column.0 - left,
                        column.1,
                        narrow.0 + reach,
                        px(total_h, scale),
                    ),
                ));
                shown.top = bubble_top(top, total_h);
                shown.width = bubble;
                shown.side = side;
            }
        }
        view.peek = Some(shown);
    }
    match target {
        Some((left, bounds)) => {
            let now = (|| {
                let pos = window.outer_position().ok()?;
                let size = window.outer_size().ok()?;
                Some((pos.x, pos.y, size.width as i32, size.height as i32))
            })();
            if now != Some(bounds) {
                set_bounds(&window, bounds);
            }
            set_extent(Some(left));
        }
        None if extent().is_some() => {
            // The bubble is gone: back to the column, where it stood.
            set_bounds(&window, (column.0, column.1, narrow.0, narrow.1));
            set_extent(None);
        }
        None => {}
    }
    if let Ok(mut last) = LAST_VIEW.lock() {
        *last = Some(view.clone());
    }
    let _ = app.emit_to(HEADS, "inbox-changed", view);
    if first_show {
        let _ = window.show();
    }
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
fn work_area_of(
    app: &AppHandle,
    pos: (i32, i32),
    size: (i32, i32),
) -> Option<(i32, i32, i32, i32)> {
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

/// Moves of the window until this moment are the app's own, not the user
/// dragging it.
static IGNORE_MOVES_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);

fn ignore_moves_for(span: Duration) {
    if let Ok(mut until) = IGNORE_MOVES_UNTIL.lock() {
        *until = Some(Instant::now() + span);
    }
}

fn moves_ignored() -> bool {
    IGNORE_MOVES_UNTIL
        .lock()
        .is_ok_and(|until| until.is_some_and(|at| Instant::now() < at))
}

/// Where the glide from `from` to `to` is after `t` (0 to 1) of its time:
/// fast at first, slowing into the edge.
fn glide_point(from: (i32, i32), to: (i32, i32), t: f64) -> (i32, i32) {
    let eased = 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3);
    (
        from.0 + (f64::from(to.0 - from.0) * eased).round() as i32,
        from.1 + (f64::from(to.1 - from.1) * eased).round() as i32,
    )
}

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
    if crate::motion::current(app) == crate::prefs::Motion::Reduce {
        ignore_moves_for(Duration::from_millis(120));
        let _ = window.set_position(PhysicalPosition::new(to.0, to.1));
        return;
    }
    ignore_moves_for(GLIDE + Duration::from_millis(120));
    let start = Instant::now();
    loop {
        let t = start.elapsed().as_secs_f64() / GLIDE.as_secs_f64();
        let (x, y) = glide_point(from, to, t);
        let _ = window.set_position(PhysicalPosition::new(x, y));
        if t >= 1.0 {
            break;
        }
        crate::motion::next_frame();
    }
    let _ = window.set_position(PhysicalPosition::new(to.0, to.1));
}

/// The heads window moved (dragged, or placed): once it stops it glides to
/// the nearer screen side, and its place is remembered.
pub fn heads_moved(app: &AppHandle, _position: PhysicalPosition<i32>) {
    // While a bubble widens the window, the window is not where the column is.
    if moves_ignored() || extent().is_some() {
        return;
    }
    let generation = HEADS_MOVES.fetch_add(1, Ordering::AcqRel) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(HEADS_SETTLE);
        if HEADS_MOVES.load(Ordering::Acquire) != generation {
            return;
        }
        crate::panel::column_moved(&app);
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
                log::warn!("could not save the chat heads place: {error}");
            }
        }
    });
}

pub(crate) fn views(webview: &tauri::Webview, kinds: &[LocalKind]) -> Result<LocalKind, String> {
    if !shell::local_webview(webview, kinds) {
        return Err("local view required".into());
    }
    shell::local_kind(webview.label()).ok_or_else(|| "local view required".into())
}

#[tauri::command]
pub fn list_inbox(webview: tauri::Webview, app: AppHandle) -> Result<View, String> {
    views(&webview, &[LocalKind::Heads])?;
    let last = LAST_VIEW.lock().ok().and_then(|last| last.clone());
    Ok(last.unwrap_or_else(|| entries(&app, Source::Heads)))
}

/// The bubble with a new message has been shown long enough, or the head is
/// being dragged: the head goes back to its own picture. Returns once the
/// window is back to a column.
#[tauri::command]
pub async fn end_peek(
    webview: tauri::Webview,
    app: AppHandle,
    account: String,
    thread: String,
) -> Result<(), String> {
    views(&webview, &[LocalKind::Heads])?;
    if let Some(state) = app.try_state::<Mutex<Inbox>>() {
        if let Ok(mut inbox) = state.lock() {
            clear_peek(&mut inbox, &account, &thread);
        }
    }
    sync_heads_now(&app);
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

/// The heads' own buttons: "open" brings the main window up, "leave" closes the heads.
#[tauri::command]
pub fn heads_action(webview: tauri::Webview, app: AppHandle, action: String) -> Result<(), String> {
    views(&webview, &[LocalKind::Heads])?;
    match action.as_str() {
        "open" => desktop::show_main(&app),
        "leave" => leave_heads(&app),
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
            unread_count: None,
            sender: None,
        }
    }

    #[test]
    fn a_bubble_takes_the_room_the_screen_has_within_limits() {
        assert_eq!(bubble_width(1920.0, 68.0), 360.0);
        assert_eq!(bubble_width(250.0, 68.0), 160.0);
        assert_eq!(bubble_width(300.0, 68.0), 200.0);
        assert_eq!(bubble_width(400.0, 68.0), 300.0);
        assert_eq!(bubble_top(10.0, 400.0), 10.0);
        assert_eq!(bubble_top(380.0, 400.0), 400.0 - 10.0 - 110.0);
        assert_eq!(bubble_top(380.0, 100.0), 10.0);
        assert_eq!(peek_height(76.0), BUBBLE_HEIGHT + 2.0 * HEAD_PADDING);
        assert_eq!(peek_height(500.0), 500.0);
        assert_eq!(head_top(2, 56.0), HEAD_PADDING + 2.0 * (56.0 + HEAD_GAP));
    }

    fn arrival(thread: &str, at: u64) -> Item {
        Item { at, ..item(thread) }
    }

    #[test]
    fn only_a_message_that_came_after_the_last_list_is_an_arrival() {
        let before = vec![arrival("1", 10), arrival("2", 20)];
        // The first list of an account is the baseline, not news.
        assert_eq!(newest_arrival(None, &before), None);
        // A new chat.
        let new_chat = vec![arrival("1", 10), arrival("2", 20), arrival("3", 30)];
        assert_eq!(
            newest_arrival(Some(&before), &new_chat).map(|i| i.thread.as_str()),
            Some("3")
        );
        // A later message in a chat already listed.
        let later = vec![arrival("1", 40), arrival("2", 20)];
        assert_eq!(
            newest_arrival(Some(&before), &later).map(|i| i.thread.as_str()),
            Some("1")
        );
        // Only the order changed.
        let reordered = vec![arrival("2", 20), arrival("1", 10)];
        assert_eq!(newest_arrival(Some(&before), &reordered), None);
        // Two arrivals: the newer one.
        let two = vec![arrival("3", 50), arrival("4", 60)];
        assert_eq!(
            newest_arrival(Some(&before), &two).map(|i| i.thread.as_str()),
            Some("4")
        );
    }

    #[test]
    fn the_glide_starts_at_the_start_ends_at_the_end_and_never_overshoots() {
        assert_eq!(glide_point((0, 100), (200, 100), 0.0), (0, 100));
        assert_eq!(glide_point((0, 100), (200, 100), 1.0), (200, 100));
        assert_eq!(glide_point((0, 100), (200, 100), 3.0), (200, 100));
        let mut last = 0;
        for step in 0..=20 {
            let (x, _) = glide_point((0, 0), (200, 0), f64::from(step) / 20.0);
            assert!((last..=200).contains(&x));
            last = x;
        }
        assert!(
            glide_point((0, 0), (200, 0), 0.5).0 > 100,
            "it slows into the edge"
        );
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

        let mut group = item("1");
        group.sender = Some(Sender {
            name: "Bob".into(),
            picture: Some("https://scontent.xx.fbcdn.net/b.jpg".into()),
        });
        assert_eq!(
            apply_privacy(group.clone(), &no_avatars)
                .sender
                .map(|s| s.picture),
            Some(None)
        );

        let mut redact = Prefs::default();
        redact.redact_mode = true;
        assert_eq!(apply_privacy(group, &redact).sender, None);
        let hidden = apply_privacy(item("1"), &redact);
        assert_eq!(
            (
                hidden.title.as_str(),
                hidden.snippet.as_str(),
                hidden.picture
            ),
            ("•••", "", None)
        );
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
                Entry {
                    account: "a1".into(),
                    account_name: String::new(),
                    item: item("1")
                };
                MAX_HEADS
            ],
            more: 4,
            size: 56,
            launcher: true,
            last: None,
            ring: Ring::default(),
            badge: crate::accent::badge_for(crate::accent::FALLBACK),
            bubble: HeadsBubble::Auto,
            peek: None,
            panel: None,
        };
        // The bubbles, the "+N" bubble and the one that brings the window back.
        assert_eq!(head_slots(&view), MAX_HEADS + 2);
    }

    #[test]
    fn a_sender_with_a_bad_name_or_picture_is_dropped_not_the_list() {
        let mut blank = item("1");
        blank.sender = Some(Sender {
            name: "  ".into(),
            picture: None,
        });
        let mut control = item("2");
        control.sender = Some(Sender {
            name: "a\u{7}b".into(),
            picture: None,
        });
        let mut bad_picture = item("3");
        bad_picture.sender = Some(Sender {
            name: "Bob".into(),
            picture: Some("javascript:alert(1)".into()),
        });
        let cleaned = clean(vec![blank, control, bad_picture]).unwrap();
        assert_eq!(cleaned[0].sender, None);
        assert_eq!(cleaned[1].sender, None);
        assert_eq!(
            cleaned[2].sender,
            Some(Sender {
                name: "Bob".into(),
                picture: None
            })
        );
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
        assert_eq!(
            cleaned[2].picture, None,
            "a picture beyond the size limit is dropped"
        );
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
        assert!(
            check_last(drawn).unwrap().picture.is_some(),
            "the page's small JPEG is kept"
        );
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
        assert!(check_last(LastChat {
            thread: "../x".into(),
            ..chat.clone()
        })
        .is_err());
        assert!(check_last(LastChat {
            title: "a\u{7}".into(),
            ..chat
        })
        .is_err());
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
        assert_eq!(
            dock((3000, 700), size, second),
            (1920 + 1280 - 68, 720 + 100 - 200)
        );
        // A window taller than the area is held at the top rather than leaving it upward.
        assert_eq!(dock((0, 50), (68, 900), (0, 0, 1920, 600)), (0, 0));
    }
}
