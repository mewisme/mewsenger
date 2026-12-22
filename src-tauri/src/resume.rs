//! Where the app was left (window, chat heads, or only the tray), so a start
//! can come back to it when the user asks for that.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Last {
    Window,
    Heads,
    Tray,
}

static NOW: Mutex<Option<Last>> = Mutex::new(None);

fn path(app: &AppHandle) -> Option<std::path::PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("last-view.json"))
}

/// Notes where the app was left; written only when it changes.
pub fn remember(app: &AppHandle, last: Last) {
    let Ok(mut now) = NOW.lock() else {
        return;
    };
    if *now == Some(last) {
        return;
    }
    *now = Some(last);
    log::info!("left at {last:?}");
    let Some(path) = path(app) else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(bytes) = serde_json::to_vec(&last) {
        let _ = std::fs::write(path, bytes);
    }
}

/// What the previous run left, if it left anything readable.
pub fn saved(app: &AppHandle) -> Option<Last> {
    let text = std::fs::read_to_string(path(app)?).ok()?;
    serde_json::from_str(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::Last;

    #[test]
    fn unreadable_state_is_no_state() {
        assert!(serde_json::from_str::<Last>("\"heads\"").is_ok());
        assert!(serde_json::from_str::<Last>("\"elsewhere\"").is_err());
    }
}
