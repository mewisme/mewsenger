//! Tells each Messenger page whether the user is really looking at it.
//!
//! Messenger marks a chat as seen while its page has the focus. A window that
//! is hidden in the tray, minimized, behind another program, or showing
//! another account's tab keeps its page "focused" as far as the page can tell
//! (see inject/36-away.js), so the page is told to act as if it were not.

use std::collections::HashMap;
use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::{accounts, desktop, prefs};

const EVERY: Duration = Duration::from_secs(1);

/// Whether `account`'s page should act as if nobody looks at it: `looking_at`
/// is the account whose page the user has in front of them, if any.
pub fn away(stay_unseen: bool, looking_at: Option<&str>, account: &str) -> bool {
    stay_unseen && looking_at != Some(account)
}

/// Starts the loop that keeps the pages informed. A page that is away is told
/// again on every round, since a reload forgets it; a page that is back is
/// told once.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut told: HashMap<String, bool> = HashMap::new();
        loop {
            std::thread::sleep(EVERY);
            let stay_unseen = prefs::current(&app).stay_unseen;
            let shown = accounts::snapshot(&app).shown_account().to_string();
            let looking_at = crate::panel::focused_account(&app)
                .or_else(|| desktop::main_active(&app).then(|| shown.clone()));
            for (label, webview) in app.webviews() {
                let Some(account) = label
                    .strip_prefix("messenger-")
                    .and_then(|_| accounts::account_of(&label))
                else {
                    continue;
                };
                let now = away(stay_unseen, looking_at.as_deref(), account);
                let before = told.insert(label.clone(), now).unwrap_or(false);
                if now != before {
                    log::info!("{account} is told it is away: {now}");
                }
                if now || before {
                    let _ = webview.eval(format!(
                        "window.__mewSetAway && window.__mewSetAway({now});"
                    ));
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::away;

    #[test]
    fn only_the_page_in_front_of_the_user_is_looked_at() {
        assert!(!away(true, Some("a1"), "a1"));
        assert!(away(true, Some("a1"), "a2"));
        assert!(away(true, None, "a1"));
    }

    #[test]
    fn nothing_is_hidden_from_the_page_when_the_choice_is_off() {
        assert!(!away(false, None, "a2"));
    }
}
