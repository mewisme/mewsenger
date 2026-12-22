//! Opt-in usage and failure events. Nothing is sent until the user agrees, and
//! a build without an address (development, CI) never sends. An event holds
//! codes only: no message text, names, ids, addresses or paths.
//!
//! Every event is also written to the local log, agreed or not.

use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{LazyLock, Mutex},
    time::Duration,
};

use serde::{Deserialize, Serialize};

pub const URL: Option<&str> = option_env!("MEWSENGER_TELEMETRY_URL");
pub const PRODUCT: &str = "mewsenger";
pub const OS: &str = "windows";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// A failing loop must not become a flood.
const MAX_PER_RUN: usize = 100;

/// What the user chose, kept beside the preferences.
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Saved {
    pub consent: Option<bool>,
    /// The question was already put in front of the user once.
    pub asked: bool,
    /// A random id for this installation, made only once the user agrees.
    pub anonymous_id: Option<String>,
}

#[derive(Default)]
struct State {
    path: Option<PathBuf>,
    saved: Saved,
    /// Events already recorded in this run.
    seen: BTreeSet<String>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);
static SESSION: LazyLock<String> = LazyLock::new(|| uuid::Uuid::new_v4().to_string());

#[derive(Default, Clone)]
pub struct Event {
    name: &'static str,
    feature: Option<String>,
    command: Option<String>,
    error_code: Option<String>,
    success: bool,
    report_id: Option<String>,
}

impl Event {
    /// Something that happened as intended.
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            success: true,
            ..Self::default()
        }
    }

    pub fn failure(name: &'static str) -> Self {
        Self {
            name,
            ..Self::default()
        }
    }

    pub fn feature(mut self, value: impl Into<String>) -> Self {
        self.feature = Some(value.into());
        self
    }

    pub fn command(mut self, value: impl Into<String>) -> Self {
        self.command = Some(value.into());
        self
    }

    pub fn code(mut self, value: impl Into<String>) -> Self {
        self.error_code = Some(value.into());
        self
    }

    pub fn report(mut self, id: impl Into<String>) -> Self {
        self.report_id = Some(id.into());
        self
    }

    /// The event as one line, which is also what makes it "the same" event.
    fn line(&self) -> String {
        let mut line = self.name.to_owned();
        for part in [
            &self.feature,
            &self.error_code,
            &self.command,
            &self.report_id,
        ]
        .into_iter()
        .flatten()
        {
            line.push(' ');
            line.push_str(part);
        }
        line
    }
}

#[derive(Serialize)]
struct Wire<'a> {
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    anonymous_id: Option<&'a str>,
    version: &'a str,
    os: &'a str,
    arch: &'a str,
    interface: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    command: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    feature: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_code: Option<&'a str>,
    success: bool,
    occurred_at: String,
    channel: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    os_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    runtime_version: Option<String>,
    session_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    report_id: Option<&'a str>,
}

/// The service takes strings of at most 128 bytes and refuses empty ones.
fn field(value: &Option<String>) -> Option<&str> {
    let value = value.as_deref()?;
    let mut end = value.len().min(128);
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    (end > 0).then(|| &value[..end])
}

fn body(event: &Event, anonymous_id: Option<&str>) -> serde_json::Value {
    let wire = Wire {
        name: event.name,
        anonymous_id,
        version: VERSION,
        os: OS,
        arch: std::env::consts::ARCH,
        interface: "desktop",
        command: field(&event.command),
        feature: field(&event.feature),
        error_code: field(&event.error_code),
        success: event.success,
        occurred_at: crate::logging::timestamp(),
        channel: "stable",
        os_version: os_version(),
        runtime_version: tauri::webview_version().ok(),
        session_id: &SESSION,
        report_id: field(&event.report_id),
    };
    serde_json::json!({ "schema": 1, "events": [wire] })
}

/// "10.0.<build>"; the major version Windows reports stays 10 on Windows 11.
#[cfg(windows)]
pub fn os_version() -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<_>>();
    let key = wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let name = wide("CurrentBuildNumber");
    let mut buffer = [0u16; 16];
    let mut bytes = std::mem::size_of_val(&buffer) as u32;
    // SAFETY: both names are terminated; `bytes` is the size of `buffer`.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != 0 {
        return None;
    }
    let length = buffer.iter().position(|c| *c == 0)?;
    Some(format!(
        "10.0.{}",
        String::from_utf16_lossy(&buffer[..length])
    ))
}

#[cfg(not(windows))]
pub fn os_version() -> Option<String> {
    None
}

fn send(event: Event, anonymous_id: Option<String>) {
    let Some(base) = URL else {
        return;
    };
    let url = format!(
        "{}/v1/products/{PRODUCT}/events",
        base.trim_end_matches('/')
    );
    let body = body(&event, anonymous_id.as_deref());
    tauri::async_runtime::spawn(async move {
        let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
        else {
            return;
        };
        // No queue and no retry: a lost event is only a missing count.
        if let Err(error) = client
            .post(url)
            .header("content-type", "application/json")
            .body(body.to_string())
            .send()
            .await
            .and_then(|response| response.error_for_status())
        {
            log::info!("could not send an event: {}", error.without_url());
        }
    });
}

/// Logs the event once per run and, if the user agreed, sends it.
pub fn record(event: Event) {
    let line = event.line();
    let consented = {
        let Ok(mut state) = STATE.lock() else {
            return;
        };
        if state.seen.len() >= MAX_PER_RUN || !state.seen.insert(line.clone()) {
            return;
        }
        (state.saved.consent == Some(true)).then(|| state.saved.anonymous_id.clone())
    };
    if event.success {
        log::info!("event {line}");
    } else {
        log::warn!("event {line}");
    }
    if let Some(anonymous_id) = consented {
        send(event, anonymous_id);
    }
}

/// The failures recorded in this run, for a report.
pub fn seen() -> Vec<String> {
    STATE
        .lock()
        .map(|state| state.seen.iter().cloned().collect())
        .unwrap_or_default()
}

pub fn saved() -> Saved {
    STATE
        .lock()
        .map(|state| state.saved.clone())
        .unwrap_or_default()
}

/// The install id, only while the user agrees to it being used.
pub fn anonymous_id() -> Option<String> {
    let saved = saved();
    saved.anonymous_id.filter(|_| saved.consent == Some(true))
}

fn change(edit: impl FnOnce(&mut Saved)) -> Result<(), String> {
    let mut state = STATE.lock().map_err(|_| "settings unavailable")?;
    let mut next = state.saved.clone();
    edit(&mut next);
    let path = state.path.clone().ok_or("settings unavailable")?;
    let bytes = serde_json::to_vec(&next).map_err(|_| "could not save")?;
    std::fs::write(path, bytes).map_err(|_| "could not save")?;
    state.saved = next;
    Ok(())
}

pub fn set_consent(allowed: bool) -> Result<(), String> {
    change(|saved| {
        saved.consent = Some(allowed);
        saved.asked = true;
        if allowed && saved.anonymous_id.is_none() {
            saved.anonymous_id = Some(uuid::Uuid::new_v4().to_string());
        }
    })?;
    if allowed {
        // Recorded before the user agreed, so it was logged but not sent.
        if let Ok(mut state) = STATE.lock() {
            state.seen.remove("app.started");
        }
        record(Event::new("app.started"));
    }
    Ok(())
}

pub fn mark_asked() {
    let _ = change(|saved| saved.asked = true);
}

pub fn init(config_dir: PathBuf) {
    let path = config_dir.join("telemetry.json");
    let saved = std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    if let Ok(mut state) = STATE.lock() {
        state.path = Some(path);
        state.saved = saved;
    }
}

#[cfg(test)]
mod tests {
    use super::{body, Event};

    #[test]
    fn absent_fields_are_left_out_and_long_ones_cut() {
        let event = Event::failure("action.failed")
            .feature("é".repeat(100))
            .code("");
        let value = body(&event, None);
        let wire = &value["events"][0];
        assert_eq!(value["schema"], 1);
        assert_eq!(wire["success"], false);
        assert_eq!(wire["feature"].as_str().map(str::len), Some(128));
        for absent in ["anonymous_id", "command", "error_code", "report_id"] {
            assert!(wire.get(absent).is_none(), "{absent}");
        }
    }
}
