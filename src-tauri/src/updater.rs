use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, Webview};
use tauri_plugin_updater::UpdaterExt;

const RELEASES_URL: &str = "https://github.com/mewisme/mewsenger/releases/latest";
const CHECK_FAILED: &str = "Could not check for updates";
const INSTALL_FAILED: &str = "Could not install the update";

#[derive(Clone, Serialize, PartialEq, Debug)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum UpdateState {
    Unconfigured,
    Idle,
    Checking,
    Available {
        version: String,
    },
    Downloading,
    /// Downloaded; it is installed when the app closes.
    Staged {
        version: String,
    },
    Ready,
    UpToDate,
    Error {
        message: String,
    },
}

impl UpdateState {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Unconfigured => "unconfigured",
            Self::Idle => "idle",
            Self::Checking => "checking",
            Self::Available { .. } => "available",
            Self::Downloading => "downloading",
            Self::Staged { .. } => "staged",
            Self::Ready => "ready",
            Self::UpToDate => "up_to_date",
            Self::Error { .. } => "error",
        }
    }
}

pub enum UpdateResult {
    CheckStarted,
    Found(String),
    NoneFound,
    InstallStarted,
    Staged(String),
    Installed,
    OpenedReleases,
    Failed(&'static str),
}

pub fn next_state(current: UpdateState, result: UpdateResult) -> UpdateState {
    if current == UpdateState::Unconfigured {
        return current;
    }
    match result {
        UpdateResult::CheckStarted => UpdateState::Checking,
        UpdateResult::Found(version) => UpdateState::Available { version },
        UpdateResult::NoneFound => UpdateState::UpToDate,
        UpdateResult::InstallStarted => UpdateState::Downloading,
        UpdateResult::Staged(version) => UpdateState::Staged { version },
        UpdateResult::Installed => UpdateState::Ready,
        UpdateResult::OpenedReleases => UpdateState::Idle,
        UpdateResult::Failed(message) => UpdateState::Error {
            message: message.into(),
        },
    }
}

pub fn configured(app: &AppHandle) -> bool {
    app.config().plugins.0.contains_key("updater")
}

pub fn initial_state(configured: bool) -> UpdateState {
    if configured {
        UpdateState::Idle
    } else {
        UpdateState::Unconfigured
    }
}

fn transition(app: &AppHandle, state: &Mutex<UpdateState>, result: UpdateResult) -> UpdateState {
    if let UpdateResult::Failed(message) = result {
        let code = if message == CHECK_FAILED {
            "check"
        } else {
            "install"
        };
        crate::telemetry::record(crate::telemetry::Event::failure("update.failed").code(code));
    }
    let next = match state.lock() {
        Ok(mut guard) => {
            let next = next_state(guard.clone(), result);
            *guard = next.clone();
            next
        }
        Err(_) => UpdateState::Error {
            message: CHECK_FAILED.into(),
        },
    };
    log::info!("update {}", next.label());
    crate::shell::emit_chrome(app, "update-status", &next);
    let _ = app.emit_to("settings", "update-status", &next);
    next
}

fn allowed(webview: &Webview) -> Result<(), String> {
    if crate::shell::local_webview(
        webview,
        &[
            crate::shell::LocalKind::Titlebar,
            crate::shell::LocalKind::Settings,
        ],
    ) {
        Ok(())
    } else {
        Err("local view required".into())
    }
}

#[tauri::command]
pub fn get_update_state(
    webview: Webview,
    state: State<'_, Mutex<UpdateState>>,
) -> Result<UpdateState, String> {
    allowed(&webview)?;
    state
        .lock()
        .map(|guard| guard.clone())
        .map_err(|_| "update state unavailable".into())
}

#[tauri::command]
pub async fn check_update(
    app: AppHandle,
    webview: Webview,
    state: State<'_, Mutex<UpdateState>>,
) -> Result<UpdateState, String> {
    allowed(&webview)?;
    Ok(check(&app, &state).await)
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    webview: Webview,
    state: State<'_, Mutex<UpdateState>>,
) -> Result<UpdateState, String> {
    allowed(&webview)?;
    Ok(install(&app, &state).await)
}

/// An update that was downloaded and waits for the app to close.
static STAGED: Mutex<Option<(tauri_plugin_updater::Update, Vec<u8>)>> = Mutex::new(None);

/// The updater. Installing ends the process on the spot, so the run is marked
/// as ended properly first.
fn updater_for(app: &AppHandle) -> tauri_plugin_updater::Result<tauri_plugin_updater::Updater> {
    app.updater_builder()
        .on_before_exit(crate::logging::end)
        .build()
}

/// Looks for an update and records what it found.
pub(crate) async fn check(app: &AppHandle, state: &Mutex<UpdateState>) -> UpdateState {
    check_found(app, state).await.0
}

/// As `check`, and the update itself when there is one.
async fn check_found(
    app: &AppHandle,
    state: &Mutex<UpdateState>,
) -> (UpdateState, Option<tauri_plugin_updater::Update>) {
    if !configured(app) {
        return (UpdateState::Unconfigured, None);
    }

    transition(app, state, UpdateResult::CheckStarted);
    let mut found = None;
    let result = match updater_for(app) {
        Ok(updater) => match updater.check().await {
            Ok(Some(update)) => {
                let version = update.version.clone();
                found = Some(update);
                UpdateResult::Found(version)
            }
            Ok(None) => UpdateResult::NoneFound,
            Err(_) => UpdateResult::Failed(CHECK_FAILED),
        },
        Err(_) => UpdateResult::Failed(CHECK_FAILED),
    };
    (transition(app, state, result), found)
}

/// Downloads `update` and keeps it for when the app closes.
async fn stage(
    app: &AppHandle,
    state: &Mutex<UpdateState>,
    update: tauri_plugin_updater::Update,
) -> UpdateState {
    transition(app, state, UpdateResult::InstallStarted);
    match update.download(|_, _| {}, || {}).await {
        Ok(bytes) => {
            let version = update.version.clone();
            if let Ok(mut staged) = STAGED.lock() {
                *staged = Some((update, bytes));
            }
            transition(app, state, UpdateResult::Staged(version))
        }
        Err(_) => transition(app, state, UpdateResult::Failed(INSTALL_FAILED)),
    }
}

/// Installs the update that was kept, if any. On Windows the installer takes
/// over and the app ends; called as the app closes.
pub fn install_staged() {
    let staged = STAGED.lock().ok().and_then(|mut staged| staged.take());
    if let Some((update, bytes)) = staged {
        let _ = update.install(bytes);
    }
}

/// Downloads and installs the newest update, then restarts into it.
pub(crate) async fn install(app: &AppHandle, state: &Mutex<UpdateState>) -> UpdateState {
    if !configured(app) {
        return UpdateState::Unconfigured;
    }
    if cfg!(feature = "portable") {
        // A running portable executable cannot replace itself.
        use tauri_plugin_opener::OpenerExt;
        let opened = app.opener().open_url(RELEASES_URL, None::<&str>).is_ok();
        let result = if opened {
            UpdateResult::OpenedReleases
        } else {
            UpdateResult::Failed(INSTALL_FAILED)
        };
        return transition(app, state, result);
    }
    // One that was downloaded already needs no second download.
    let staged = STAGED.lock().ok().and_then(|mut staged| staged.take());
    if let Some((update, bytes)) = staged {
        transition(app, state, UpdateResult::Installed);
        if update.install(bytes).is_err() {
            return transition(app, state, UpdateResult::Failed(INSTALL_FAILED));
        }
        app.restart()
    }
    let update = match updater_for(app) {
        Ok(updater) => updater.check().await,
        Err(error) => Err(error),
    };
    let update = match update {
        Ok(Some(update)) => update,
        Ok(None) => return transition(app, state, UpdateResult::NoneFound),
        Err(_) => return transition(app, state, UpdateResult::Failed(INSTALL_FAILED)),
    };
    transition(app, state, UpdateResult::InstallStarted);
    if update.download_and_install(|_, _| {}, || {}).await.is_err() {
        return transition(app, state, UpdateResult::Failed(INSTALL_FAILED));
    }
    transition(app, state, UpdateResult::Installed);
    app.restart()
}

const SCHEDULER_START_DELAY: std::time::Duration = std::time::Duration::from_secs(20);
const SCHEDULER_TICK: std::time::Duration = std::time::Duration::from_secs(600);

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Checks for updates by itself: once after start when asked to, and then
/// whenever the chosen schedule says one is due. The choices are read each
/// round, so changes in Settings apply without a restart.
pub fn start_scheduler(app: AppHandle) {
    if !configured(&app) {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(SCHEDULER_START_DELAY);
        let mut first = true;
        loop {
            let prefs = crate::prefs::current(&app);
            let now = unix_now();
            let state = app.state::<Mutex<UpdateState>>();
            let waiting = matches!(state.lock().as_deref(), Ok(UpdateState::Staged { .. }));
            let due = prefs.update_mode.checks()
                && !waiting
                && (first || prefs.update_schedule.due(prefs.last_update_check, now));
            first = false;
            if due {
                crate::prefs::record_update_check(&app, now);
                let (found, update) = tauri::async_runtime::block_on(check_found(&app, &state));
                // A portable executable cannot replace itself: it only says so.
                if matches!(found, UpdateState::Available { .. }) && !cfg!(feature = "portable") {
                    match (prefs.update_mode, update) {
                        (crate::prefs::UpdateMode::Immediate, _) => {
                            tauri::async_runtime::block_on(install(&app, &state));
                        }
                        (crate::prefs::UpdateMode::OnExit, Some(update)) => {
                            tauri::async_runtime::block_on(stage(&app, &state, update));
                        }
                        _ => {}
                    }
                }
            }
            std::thread::sleep(SCHEDULER_TICK);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unconfigured_never_leaves_its_state() {
        for result in [
            UpdateResult::CheckStarted,
            UpdateResult::Found("1.0.0".into()),
            UpdateResult::Installed,
        ] {
            assert_eq!(
                next_state(UpdateState::Unconfigured, result),
                UpdateState::Unconfigured
            );
        }
    }

    #[test]
    fn a_normal_update_walks_through_every_state() {
        let mut state = initial_state(true);
        state = next_state(state, UpdateResult::CheckStarted);
        assert_eq!(state, UpdateState::Checking);
        state = next_state(state, UpdateResult::Found("0.2.0".into()));
        assert_eq!(
            state,
            UpdateState::Available {
                version: "0.2.0".into()
            }
        );
        state = next_state(state, UpdateResult::InstallStarted);
        assert_eq!(state, UpdateState::Downloading);
        state = next_state(state, UpdateResult::Installed);
        assert_eq!(state, UpdateState::Ready);
    }

    #[test]
    fn a_staged_update_waits_and_can_still_be_installed_now() {
        let mut state = next_state(initial_state(true), UpdateResult::InstallStarted);
        state = next_state(state, UpdateResult::Staged("0.5.0".into()));
        assert_eq!(state.label(), "staged");
        state = next_state(state, UpdateResult::Installed);
        assert_eq!(state, UpdateState::Ready);
    }

    #[test]
    fn failures_carry_only_the_fixed_message_and_can_be_retried() {
        let state = next_state(UpdateState::Checking, UpdateResult::Failed(CHECK_FAILED));
        assert_eq!(
            state,
            UpdateState::Error {
                message: CHECK_FAILED.into()
            }
        );
        assert_eq!(
            next_state(state, UpdateResult::NoneFound),
            UpdateState::UpToDate
        );
        assert_eq!(initial_state(false), UpdateState::Unconfigured);
    }

    #[test]
    fn portable_hand_off_returns_to_idle() {
        assert_eq!(
            next_state(
                UpdateState::Available {
                    version: "1".into()
                },
                UpdateResult::OpenedReleases
            ),
            UpdateState::Idle
        );
    }
}
