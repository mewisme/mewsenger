//! The local log, on by default, and what tells the next start how this run
//! ended. Only the app's own messages are written, with addresses, paths and
//! long numbers removed: the log is meant to be sent with a bug report.

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex, OnceLock,
    },
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_log::{RotationStrategy, Target, TargetKind};

const FILE_NAME: &str = "mewsenger";
/// One file of this size is kept besides the one being written.
const MAX_FILE: u128 = 512 * 1024;

pub fn timestamp() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Removes what could say who the user is or whom they talk to.
pub fn redact(text: &str) -> String {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default();
    redact_with(text, &home)
}

fn redact_with(text: &str, home: &str) -> String {
    let text = if home.len() > 3 {
        text.replace(home, "~")
            .replace(&home.replace('\\', "/"), "~")
            .replace(&home.replace('\\', "\\\\"), "~")
    } else {
        text.to_owned()
    };
    let mut out = String::with_capacity(text.len());
    for token in text.split_inclusive(char::is_whitespace) {
        let word = token.trim_end();
        let space = &token[word.len()..];
        if word.contains("://") {
            out.push_str("<url>");
        } else if word.contains('@') && word.contains('.') {
            out.push_str("<email>");
        } else {
            push_without_ids(&mut out, word);
        }
        out.push_str(space);
    }
    out
}

/// Copies `word`, replacing runs of six or more digits (thread, user and
/// message ids).
fn push_without_ids(out: &mut String, word: &str) {
    let mut rest = word;
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        out.push_str(&rest[..start]);
        let digits = &rest[start..];
        let end = digits
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(digits.len());
        // An error number written in hex says nothing about anyone.
        let id = end >= 6 && !out.ends_with("0x");
        out.push_str(if id { "<n>" } else { &digits[..end] });
        rest = &digits[end..];
    }
    out.push_str(rest);
}

/// Starts writing the log. A log that cannot be opened never stops the app.
pub fn init(app: &AppHandle) {
    let mut targets = vec![Target::new(TargetKind::LogDir {
        file_name: Some(FILE_NAME.into()),
    })];
    if cfg!(debug_assertions) {
        targets.push(Target::new(TargetKind::Stdout));
    }
    let plugin = tauri_plugin_log::Builder::new()
        .clear_targets()
        .targets(targets)
        .clear_format()
        .format(|out, message, record| {
            out.finish(format_args!(
                "{} {} {}",
                timestamp(),
                record.level(),
                redact(&message.to_string())
            ))
        })
        .level(log::LevelFilter::Info)
        .filter(|metadata| metadata.target().starts_with("mewsenger"))
        .max_file_size(MAX_FILE)
        .rotation_strategy(RotationStrategy::KeepSome(1))
        .build();
    if let Err(error) = app.plugin(plugin) {
        eprintln!("could not start the log: {error}");
    }
}

/// Reads and per-message traffic, which would push everything else out of a
/// log of this size.
fn is_noisy(command: &str) -> bool {
    command.starts_with("get_")
        || command.starts_with("list_")
        || matches!(
            command,
            "notification_event" | "translate_text" | "end_peek" | "mcp_info" | "log_view_error"
        )
}

/// Notes that a view asked for something, so every feature that goes through a
/// command shows in the log without saying anything of its own.
pub fn command(command: &str, view: &str) {
    if !is_noisy(command) {
        log::info!("command {command} from {view}");
    }
}

/// How many view errors one run keeps.
const MAX_VIEW_ERRORS: u32 = 100;
static VIEW_ERRORS: AtomicU32 = AtomicU32::new(0);

/// What a local view failed at: a command that was refused, or its own script.
#[tauri::command]
pub fn log_view_error(webview: tauri::Webview, what: String, detail: String) -> Result<(), String> {
    if webview.label().starts_with("messenger-") {
        return Err("local view required".into());
    }
    if VIEW_ERRORS.fetch_add(1, Ordering::Relaxed) < MAX_VIEW_ERRORS {
        let clip = |text: &str| text.chars().take(120).collect::<String>();
        log::warn!(
            "view {} failed: {} {}",
            webview.label(),
            clip(&what),
            clip(&detail)
        );
    }
    Ok(())
}

/// The newest log files, newest first.
pub fn files(app: &AppHandle) -> Vec<PathBuf> {
    let Ok(dir) = app.path().app_log_dir() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.starts_with(FILE_NAME) && name.contains(".log")
        })
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    files.sort_by_key(|file| std::cmp::Reverse(file.0));
    files.into_iter().take(2).map(|(_, path)| path).collect()
}

/// Where the program failed; never the panic's message, which may hold data.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PanicSite {
    pub file: String,
    pub line: u32,
}

#[derive(Serialize, Deserialize, Default)]
struct Run {
    running: bool,
    panic: Option<PanicSite>,
    /// Unix seconds of the last restart after the browser process died.
    #[serde(default)]
    restarted_at: u64,
}

/// How the previous run ended.
#[derive(Default, Debug, PartialEq)]
pub struct Previous {
    pub unclean: bool,
    pub panic: Option<PanicSite>,
}

static RUN_FILE: OnceLock<PathBuf> = OnceLock::new();
static RUN: Mutex<()> = Mutex::new(());

fn read(path: &Path) -> Run {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn update(change: impl FnOnce(&mut Run)) {
    let Some(path) = RUN_FILE.get() else {
        return;
    };
    // A panic while this is held must still be recorded.
    let _guard = RUN.try_lock();
    let mut run = read(path);
    change(&mut run);
    if let Ok(bytes) = serde_json::to_vec(&run) {
        let _ = std::fs::write(path, bytes);
    }
}

/// Marks this run as going and says how the last one ended.
pub fn begin(app: &AppHandle) -> Previous {
    let Ok(dir) = app.path().app_config_dir() else {
        return Previous::default();
    };
    let _ = std::fs::create_dir_all(&dir);
    let path = RUN_FILE.get_or_init(|| dir.join("run.json"));
    let run = read(path);
    let previous = Previous {
        unclean: run.running,
        panic: run.panic.filter(|_| run.running),
    };
    update(|run| {
        run.running = true;
        run.panic = None;
    });
    previous
}

/// The app is ending the ordinary way.
pub fn end() {
    update(|run| run.running = false);
}

/// Whether a restart is allowed now; at most one every five minutes, so a
/// failure that comes back at once cannot loop.
pub fn may_restart() -> bool {
    let now = u64::try_from(chrono::Utc::now().timestamp()).unwrap_or(0);
    let mut allowed = false;
    update(|run| {
        allowed = now.saturating_sub(run.restarted_at) > 300;
        if allowed {
            run.restarted_at = now;
        }
    });
    allowed
}

/// Records where a panic happened before the default report of it.
pub fn hook_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(location) = info.location() {
            let file = location
                .file()
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or_default()
                .to_owned();
            let line = location.line();
            log::error!("panic at {file}:{line}");
            update(|run| run.panic = Some(PanicSite { file, line }));
        }
        default(info);
    }));
}

/// Windows ends the app at sign-out or shutdown without the ordinary exit;
/// that is not a failure.
#[cfg(windows)]
pub fn watch_session_end(window: &tauri::Window) {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::WM_ENDSESSION;

    unsafe extern "system" fn procedure(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        if message == WM_ENDSESSION && wparam != 0 {
            end();
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }

    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    // SAFETY: called on the thread that owns the window; the procedure lives
    // for the whole program and keeps no data.
    unsafe {
        SetWindowSubclass(hwnd.0 as _, Some(procedure), 1, 0);
    }
}

#[cfg(not(windows))]
pub fn watch_session_end(_window: &tauri::Window) {}

#[cfg(test)]
mod tests {
    use super::redact_with;

    #[test]
    fn addresses_paths_and_ids_are_removed() {
        let text = r"failed C:\Users\An\app 100012965707151 at https://x.test/t/9?k=1 for a@b.com";
        assert_eq!(
            redact_with(text, r"C:\Users\An"),
            r"failed ~\app <n> at <url> for <email>"
        );
    }

    #[test]
    fn versions_and_line_numbers_stay() {
        assert_eq!(
            redact_with("v0.4.1 error 0x80070005 inbox.rs:812", ""),
            "v0.4.1 error 0x80070005 inbox.rs:812"
        );
    }
}
