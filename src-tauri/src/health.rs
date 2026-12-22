//! Noticing that something broke: WebView2 processes that die, pages that stop
//! answering, what the page reports about itself and a chat panel that flashes.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use tauri::AppHandle;

use crate::telemetry::{record, Event};

/// A page that loaded says something (its session, its unread count) long
/// before this.
const SILENT_AFTER: Duration = Duration::from_secs(90);
/// A renderer that dies again sooner than this is left alone.
const RELOAD_EVERY: Duration = Duration::from_secs(120);
/// A panel closed this soon after opening was not closed by the user.
const FLASH: Duration = Duration::from_secs(1);

const PROBES: [&str; 4] = ["chat_list", "composer", "message_list", "panel_layout"];
const HOOK_STATES: [&str; 3] = ["shape-mismatch", "no-match", "blocked"];
const RELOAD_REASONS: [&str; 4] = ["slept", "socket_down", "chats_error", "chats_stuck"];

/// Per page label: when it loaded and whether it has been heard since.
static PAGES: Mutex<Option<HashMap<String, (Instant, bool)>>> = Mutex::new(None);
static RELOADED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
static PANEL_OPENED: Mutex<Option<Instant>> = Mutex::new(None);

fn pages<T>(act: impl FnOnce(&mut HashMap<String, (Instant, bool)>) -> T) -> Option<T> {
    PAGES
        .lock()
        .ok()
        .map(|mut pages| act(pages.get_or_insert_default()))
}

/// A Messenger page finished loading.
pub fn page_loaded(label: &str) {
    let label = label.to_owned();
    let loaded = Instant::now();
    pages(|pages| pages.insert(label.clone(), (loaded, false)));
    std::thread::spawn(move || {
        std::thread::sleep(SILENT_AFTER);
        // Loaded again since, closed or heard: nothing to say.
        if pages(|pages| pages.get(&label) == Some(&(loaded, false))) == Some(true) {
            record(Event::failure("page.bridge_silent"));
        }
    });
}

pub fn heard(label: &str) {
    pages(|pages| {
        if let Some(page) = pages.get_mut(label) {
            page.1 = true;
        }
    });
}

pub fn page_closed(label: &str) {
    pages(|pages| pages.remove(label));
}

fn name_like(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

/// The page features that say when they give up (see 22-ipc.js).
const FEATURES: [&str; 10] = [
    "unread",
    "quick_reply",
    "translate",
    "theme",
    "read_ahead",
    "download",
    "reply_click",
    "typing_privacy",
    "inbox",
    "account_name",
];

/// `value`, when it is one of `known`.
fn one_of(value: Option<&str>, known: &[&'static str]) -> Option<&'static str> {
    value.and_then(|value| known.iter().find(|k| **k == value).copied())
}

/// The event for what a page reports about itself. The page is not trusted:
/// every value is one of a few, or a module name of a safe shape.
fn page_event(what: &str, feature: Option<&str>, code: Option<&str>) -> Option<Event> {
    match what {
        "hook_failed" => Some(
            Event::failure("page.hook_failed")
                .feature(feature.filter(|f| name_like(f))?)
                .code(one_of(code, &HOOK_STATES)?),
        ),
        "dom_mismatch" => {
            Some(Event::failure("page.dom_mismatch").feature(one_of(feature, &PROBES)?))
        }
        "feature_failed" => Some(
            Event::failure("action.failed")
                .feature(one_of(feature, &FEATURES)?)
                .code(code.filter(|c| name_like(c))?),
        ),
        "page_reloaded" => {
            Some(Event::failure("page.reloaded").code(one_of(code, &RELOAD_REASONS)?))
        }
        _ => None,
    }
}

pub fn page_diag(what: &str, feature: Option<&str>, code: Option<&str>) -> Result<(), String> {
    record(page_event(what, feature, code).ok_or("invalid report")?);
    Ok(())
}

pub fn panel_opened() {
    if let Ok(mut opened) = PANEL_OPENED.lock() {
        *opened = Some(Instant::now());
    }
}

pub fn panel_closed() {
    let flashed = PANEL_OPENED
        .lock()
        .ok()
        .and_then(|mut opened| opened.take())
        .is_some_and(|at| at.elapsed() < FLASH);
    if flashed {
        record(Event::failure("panel.flapped"));
    }
}

fn may_reload(label: &str) -> bool {
    let Ok(mut reloaded) = RELOADED.lock() else {
        return false;
    };
    let reloaded = reloaded.get_or_insert_default();
    if reloaded
        .get(label)
        .is_some_and(|at| at.elapsed() < RELOAD_EVERY)
    {
        return false;
    }
    reloaded.insert(label.to_owned(), Instant::now());
    true
}

/// Recovers from the death of a page's processes: a dead renderer is reloaded,
/// a dead browser process takes the whole app with it, so the app restarts.
#[cfg(windows)]
pub fn watch(app: &AppHandle, webview: &tauri::Webview) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2ProcessFailedEventArgs2, COREWEBVIEW2_PROCESS_FAILED_KIND,
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
        COREWEBVIEW2_PROCESS_FAILED_REASON,
    };
    use webview2_com::ProcessFailedEventHandler;
    use windows::core::Interface;

    let app = app.clone();
    let page = webview.clone();
    let registered = webview.with_webview(move |platform| unsafe {
        let Ok(core) = platform.controller().CoreWebView2() else {
            return;
        };
        let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            args.ProcessFailedKind(&mut kind)?;
            let mut reason = COREWEBVIEW2_PROCESS_FAILED_REASON::default();
            if let Ok(args) = args.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
                let _ = args.Reason(&mut reason);
            }
            let browser = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
            let renderer = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED;
            let name = if browser {
                "browser_exited"
            } else if renderer {
                "renderer_exited"
            } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE {
                "unresponsive"
            } else {
                "other"
            };
            record(
                Event::failure("webview.failed")
                    .feature(name)
                    .code(format!("kind{}-reason{}", kind.0, reason.0)),
            );
            if browser && crate::logging::may_restart() {
                let app = app.clone();
                std::thread::spawn(move || app.restart());
            } else if renderer && may_reload(page.label()) {
                let page = page.clone();
                std::thread::spawn(move || {
                    if let Err(error) = page.reload() {
                        log::warn!("could not reload a failed page: {error}");
                    }
                });
            }
            Ok(())
        }));
        let mut token = 0;
        if let Err(error) = core.add_ProcessFailed(&handler, &mut token) {
            log::warn!("could not watch a page's processes: {error}");
        }
    });
    if let Err(error) = registered {
        log::warn!("could not watch a page's processes: {error}");
    }
}

#[cfg(not(windows))]
pub fn watch(_app: &AppHandle, _webview: &tauri::Webview) {}

#[cfg(test)]
mod tests {
    use super::page_event;

    #[test]
    fn a_page_can_only_report_known_shapes() {
        assert!(page_event(
            "hook_failed",
            Some("MWDesktopNotifications"),
            Some("no-match")
        )
        .is_some());
        assert!(page_event("dom_mismatch", Some("composer"), None).is_some());
        assert!(page_event("page_reloaded", None, Some("slept")).is_some());
        assert!(page_event("feature_failed", Some("theme"), Some("TypeError")).is_some());
        for (what, feature, code) in [
            ("hook_failed", Some("a b"), Some("no-match")),
            ("hook_failed", Some("x"), Some("free text")),
            ("dom_mismatch", Some("something"), None),
            ("page_reloaded", None, Some("because")),
            ("feature_failed", Some("theme"), Some("free text")),
            ("feature_failed", Some("anything"), Some("Error")),
            ("other", None, None),
        ] {
            assert!(page_event(what, feature, code).is_none(), "{what}");
        }
    }
}
