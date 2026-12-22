//! The support report: a small zip of the log and the app's state that the
//! user reads before saving or sending it, and the commands Settings uses for
//! it and for the consent to send events.

use std::{
    io::{Cursor, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, Webview};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

use crate::{
    logging::Previous,
    shell::LocalKind,
    telemetry::{self, Event},
};

pub const UPLOAD_URL: Option<&str> = option_env!("MEWSENGER_DIAGNOSTICS_URL");
/// Limits of the service that receives reports.
const MAX_ZIP: usize = 2 * 1024 * 1024;
const MAX_ENTRY: usize = 2 * 1024 * 1024;
const MAX_DESCRIPTION: usize = 4000;

static UNCLEAN: AtomicBool = AtomicBool::new(false);
static DISMISSED: AtomicBool = AtomicBool::new(false);
static NOTICED: AtomicBool = AtomicBool::new(false);
static SNAPSHOT: Mutex<Option<Snapshot>> = Mutex::new(None);

#[derive(Clone)]
struct File {
    path: &'static str,
    data: String,
    truncated: bool,
}

/// What a report holds, taken once so that what is shown is what is sent.
#[derive(Clone)]
struct Snapshot {
    bundle_id: String,
    created_at: String,
    files: Vec<File>,
}

#[derive(Serialize)]
struct ManifestFile {
    path: &'static str,
    bytes: usize,
    truncated: bool,
}

#[derive(Serialize)]
struct Manifest<'a> {
    schema: u8,
    product: &'a str,
    bundle_id: &'a str,
    anonymous_id: Option<String>,
    version: &'a str,
    os: &'a str,
    arch: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    os_version: Option<String>,
    created_at: &'a str,
    files: Vec<ManifestFile>,
}

/// Keeps the newest part of `text`, from a line start, within `max` bytes.
fn tail(text: &str, max: usize) -> (&str, bool) {
    if text.len() <= max {
        return (text, false);
    }
    let mut start = text.len() - max;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let rest = &text[start..];
    let rest = rest.find('\n').map_or(rest, |end| &rest[end + 1..]);
    (rest, true)
}

fn manifest(snapshot: &Snapshot, files: &[File]) -> Result<String, String> {
    serde_json::to_string_pretty(&Manifest {
        schema: 1,
        product: telemetry::PRODUCT,
        bundle_id: &snapshot.bundle_id,
        anonymous_id: telemetry::anonymous_id(),
        version: telemetry::VERSION,
        os: telemetry::OS,
        arch: std::env::consts::ARCH,
        os_version: telemetry::os_version(),
        created_at: &snapshot.created_at,
        files: files
            .iter()
            .map(|file| ManifestFile {
                path: file.path,
                bytes: file.data.len(),
                truncated: file.truncated,
            })
            .collect(),
    })
    .map_err(|_| "could not build the report".into())
}

fn zip(manifest: &str, files: &[File]) -> Result<Vec<u8>, String> {
    let fail = |_| "could not build the report".to_string();
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let entries = std::iter::once(("manifest.json", manifest))
        .chain(files.iter().map(|file| (file.path, file.data.as_str())));
    for (path, data) in entries {
        writer.start_file(path, options).map_err(fail)?;
        writer
            .write_all(data.as_bytes())
            .map_err(|_| "could not build the report")?;
    }
    Ok(writer.finish().map_err(fail)?.into_inner())
}

/// The zip and its manifest, with the oldest log lines dropped until it fits.
fn build(snapshot: &Snapshot, description: &str) -> Result<(Vec<u8>, String), String> {
    let mut files = snapshot.files.clone();
    let description: String = description.trim().chars().take(MAX_DESCRIPTION).collect();
    if !description.is_empty() {
        files.push(File {
            path: "description.txt",
            data: description,
            truncated: false,
        });
    }
    loop {
        let manifest = manifest(snapshot, &files)?;
        let bytes = zip(&manifest, &files)?;
        if bytes.len() <= MAX_ZIP {
            return Ok((bytes, manifest));
        }
        let largest = files
            .iter_mut()
            .filter(|file| file.path.starts_with("logs/") && !file.data.is_empty())
            .max_by_key(|file| file.data.len())
            .ok_or("the report is too large")?;
        let keep = tail(&largest.data, largest.data.len() / 2).0.len();
        largest.data.drain(..largest.data.len() - keep);
        largest.truncated = true;
    }
}

fn state_json(app: &AppHandle) -> Result<String, String> {
    let config = crate::accounts::snapshot(app);
    let sessions = app
        .state::<Mutex<crate::notifications::Registry>>()
        .lock()
        .map(|registry| {
            config
                .open
                .iter()
                .map(|id| {
                    let state = registry.get(id);
                    serde_json::json!({
                        "account": id,
                        "signed_in": state.and_then(|s| s.session()),
                        "unread_known": state.is_some_and(|s| s.unread().is_some()),
                    })
                })
                .collect::<Vec<_>>()
        })
        .map_err(|_| "status unavailable")?;
    serde_json::to_string_pretty(&serde_json::json!({
        "app": crate::diagnostics::collect(app)?,
        "accounts": config.accounts.len(),
        "tabs": sessions,
        "preferences": crate::prefs::current(app),
        "events": telemetry::seen(),
    }))
    .map_err(|_| "could not build the report".into())
}

fn snapshot(app: &AppHandle) -> Result<Snapshot, String> {
    let mut files = Vec::new();
    for (path, name) in crate::logging::files(app)
        .iter()
        .zip(["logs/app.log", "logs/app.1.log"])
    {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let (kept, truncated) = tail(&text, MAX_ENTRY);
        files.push(File {
            path: name,
            data: kept.to_owned(),
            truncated,
        });
    }
    files.push(File {
        path: "state.json",
        data: state_json(app)?,
        truncated: false,
    });
    Ok(Snapshot {
        bundle_id: uuid::Uuid::new_v4().to_string(),
        created_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        files,
    })
}

fn held() -> Result<Snapshot, String> {
    SNAPSHOT
        .lock()
        .ok()
        .and_then(|held| held.clone())
        .ok_or_else(|| "create the report first".into())
}

#[derive(Serialize, Clone)]
pub struct SupportState {
    telemetry_available: bool,
    telemetry: Option<bool>,
    ask_consent: bool,
    upload_available: bool,
    unclean_exit: bool,
}

fn support_state() -> SupportState {
    let consent = telemetry::saved().consent;
    let dismissed = DISMISSED.load(Ordering::Relaxed);
    SupportState {
        telemetry_available: telemetry::URL.is_some(),
        telemetry: consent,
        ask_consent: telemetry::URL.is_some() && consent.is_none() && !dismissed,
        upload_available: UPLOAD_URL.is_some(),
        unclean_exit: UNCLEAN.load(Ordering::Relaxed) && !dismissed,
    }
}

fn changed(app: &AppHandle) -> SupportState {
    let state = support_state();
    let _ = app.emit_to("settings", "support-changed", state.clone());
    state
}

/// Records how the last run ended and that this one started.
pub fn init(app: &AppHandle, previous: Previous) {
    if let Ok(dir) = app.path().app_config_dir() {
        telemetry::init(dir);
    }
    log::info!("Mewsenger {} started", telemetry::VERSION);
    telemetry::record(Event::new("app.started"));
    if let Some(site) = previous.panic {
        telemetry::record(
            Event::failure("app.panic")
                .feature("rust")
                .code(site.file)
                .command(site.line.to_string()),
        );
    }
    if previous.unclean {
        telemetry::record(Event::failure("app.unclean_exit"));
        // A development run is stopped from outside all the time.
        UNCLEAN.store(!cfg!(debug_assertions), Ordering::Relaxed);
    }
}

/// Opens Settings, once per run, when there is something to put in front of
/// the user: the question about events, or that the last run died.
pub fn notice(app: &AppHandle) {
    if NOTICED.swap(true, Ordering::AcqRel) {
        return;
    }
    let saved = telemetry::saved();
    let ask = telemetry::URL.is_some() && saved.consent.is_none() && !saved.asked;
    if ask {
        telemetry::mark_asked();
    }
    if ask || UNCLEAN.load(Ordering::Relaxed) {
        crate::shell::open_settings(app);
    }
}

fn allowed(webview: &Webview) -> Result<(), String> {
    if crate::shell::local_webview(webview, &[LocalKind::Settings]) {
        Ok(())
    } else {
        Err("settings view required".into())
    }
}

#[tauri::command]
pub fn get_support_state(webview: Webview) -> Result<SupportState, String> {
    allowed(&webview)?;
    Ok(support_state())
}

#[tauri::command]
pub fn set_telemetry_consent(
    app: AppHandle,
    webview: Webview,
    allowed: bool,
) -> Result<SupportState, String> {
    self::allowed(&webview)?;
    telemetry::set_consent(allowed)?;
    Ok(changed(&app))
}

#[tauri::command]
pub fn dismiss_support_notice(app: AppHandle, webview: Webview) -> Result<SupportState, String> {
    allowed(&webview)?;
    DISMISSED.store(true, Ordering::Relaxed);
    Ok(changed(&app))
}

#[derive(Serialize)]
pub struct PreviewFile {
    path: String,
    bytes: usize,
    truncated: bool,
    text: String,
}

#[derive(Serialize)]
pub struct Preview {
    bytes: usize,
    files: Vec<PreviewFile>,
}

#[tauri::command]
pub async fn create_report(app: AppHandle, webview: Webview) -> Result<Preview, String> {
    allowed(&webview)?;
    let mut taken = snapshot(&app)?;
    let (bytes, manifest) = build(&taken, "")?;
    // What had to be dropped to fit is dropped from the preview too.
    let listed: serde_json::Value =
        serde_json::from_str(&manifest).map_err(|_| "could not build the report")?;
    for file in &mut taken.files {
        let entry = listed["files"]
            .as_array()
            .and_then(|files| files.iter().find(|entry| entry["path"] == file.path));
        if let Some(entry) = entry {
            let size = entry["bytes"].as_u64().unwrap_or(0) as usize;
            file.data.drain(..file.data.len().saturating_sub(size));
            file.truncated = entry["truncated"] == true;
        }
    }
    let files = std::iter::once(("manifest.json", manifest.as_str(), false))
        .chain(
            taken
                .files
                .iter()
                .map(|file| (file.path, file.data.as_str(), file.truncated)),
        )
        .map(|(path, text, truncated)| PreviewFile {
            path: path.into(),
            bytes: text.len(),
            truncated,
            text: text.into(),
        })
        .collect();
    let preview = Preview {
        bytes: bytes.len(),
        files,
    };
    *SNAPSHOT.lock().map_err(|_| "report unavailable")? = Some(taken);
    Ok(preview)
}

/// Writes the report where the user chooses; false when they cancel.
#[tauri::command]
pub async fn save_report(
    app: AppHandle,
    webview: Webview,
    description: String,
) -> Result<bool, String> {
    allowed(&webview)?;
    let (bytes, _) = build(&held()?, &description)?;
    let name = format!(
        "mewsenger-report-{}.zip",
        chrono::Local::now().format("%Y%m%d-%H%M")
    );
    let mut dialog = rfd::AsyncFileDialog::new().set_file_name(name);
    if let Ok(dir) = app.path().download_dir() {
        dialog = dialog.set_directory(dir);
    }
    if let Some(main) = app.get_window("main") {
        dialog = dialog.set_parent(&main);
    }
    let Some(file) = dialog.save_file().await else {
        return Ok(false);
    };
    file.write(&bytes)
        .await
        .map_err(|_| "could not save the report")?;
    Ok(true)
}

#[derive(Serialize)]
pub struct Sent {
    report_id: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The service's answer, or why it refused, as a short code.
fn parse_answer(status: u16, body: &str) -> Result<String, String> {
    let value: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    let short = |text: &str| {
        !text.is_empty()
            && text.len() <= 40
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    };
    if matches!(status, 200 | 201) {
        return value["report_id"]
            .as_str()
            .filter(|id| short(id))
            .map(str::to_owned)
            .ok_or_else(|| "invalid_answer".into());
    }
    Err(value["error"]
        .as_str()
        .filter(|code| short(code))
        .map_or_else(|| format!("http_{status}"), str::to_owned))
}

async fn upload(base: &str, bundle_id: &str, bytes: Vec<u8>) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|_| "network")?;
    let mut request = client
        .post(format!(
            "{}/v1/products/{}/reports",
            base.trim_end_matches('/'),
            telemetry::PRODUCT
        ))
        .header("content-type", "application/zip")
        .header("content-length", bytes.len())
        .header("idempotency-key", bundle_id)
        .header("x-content-sha256", hex(&Sha256::digest(&bytes)))
        .header("x-version", telemetry::VERSION)
        .header("x-os", telemetry::OS)
        .header("x-arch", std::env::consts::ARCH)
        .header(
            "x-report-kind",
            if UNCLEAN.load(Ordering::Relaxed) {
                "crash"
            } else {
                "bug"
            },
        );
    if let Some(id) = telemetry::anonymous_id() {
        request = request.header("x-anonymous-id", id);
    }
    if let Some(version) = telemetry::os_version() {
        request = request.header("x-os-version", version);
    }
    let response = request.body(bytes).send().await.map_err(|_| "network")?;
    let status = response.status().as_u16();
    let body = response.text().await.map_err(|_| "network")?;
    parse_answer(status, &body)
}

#[tauri::command]
pub async fn send_report(webview: Webview, description: String) -> Result<Sent, String> {
    allowed(&webview)?;
    let base = UPLOAD_URL.ok_or("sending is not available")?;
    let snapshot = held()?;
    let (bytes, _) = build(&snapshot, &description)?;
    let report_id = upload(base, &snapshot.bundle_id, bytes)
        .await
        .inspect_err(|code| log::warn!("could not send the report: {code}"))?;
    telemetry::record(Event::new("report.sent").report(report_id.clone()));
    // Sent: another report is another bundle.
    if let Ok(mut held) = SNAPSHOT.lock() {
        *held = None;
    }
    Ok(Sent { report_id })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(log: String) -> Snapshot {
        Snapshot {
            bundle_id: "00000000-0000-4000-8000-000000000000".into(),
            created_at: "2026-01-01T00:00:00Z".into(),
            files: vec![File {
                path: "logs/app.log",
                data: log,
                truncated: false,
            }],
        }
    }

    /// Text that deflate cannot shrink much.
    fn noise(bytes: usize) -> String {
        let mut text = String::with_capacity(bytes + 100);
        while text.len() < bytes {
            text.push_str(&uuid::Uuid::new_v4().simple().to_string());
            text.push_str(&uuid::Uuid::new_v4().simple().to_string());
            text.push('\n');
        }
        text
    }

    fn entries(bytes: &[u8]) -> Vec<String> {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        (0..archive.len())
            .map(|i| archive.by_index(i).unwrap().name().unwrap().into_owned())
            .collect()
    }

    #[test]
    fn the_same_snapshot_and_words_make_the_same_bytes() {
        let taken = snapshot("line\n".into());
        let (first, manifest) = build(&taken, "  it froze  ").unwrap();
        assert_eq!(first, build(&taken, "it froze").unwrap().0);
        assert_eq!(
            entries(&first),
            ["manifest.json", "logs/app.log", "description.txt"]
        );
        let value: serde_json::Value = serde_json::from_str(&manifest).unwrap();
        assert_eq!(value["anonymous_id"], serde_json::Value::Null);
        assert_eq!(value["files"][1]["bytes"], 8);
    }

    #[test]
    fn a_log_too_large_to_send_loses_its_oldest_lines() {
        let mut log = noise(5 * 1024 * 1024);
        log.push_str("newest line\n");
        let (bytes, manifest) = build(&snapshot(log), "").unwrap();
        assert!(bytes.len() <= MAX_ZIP);
        let value: serde_json::Value = serde_json::from_str(&manifest).unwrap();
        assert_eq!(value["files"][0]["truncated"], true);
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut kept = String::new();
        std::io::Read::read_to_string(&mut archive.by_name("logs/app.log").unwrap(), &mut kept)
            .unwrap();
        assert!(kept.ends_with("newest line\n"));
    }

    #[test]
    fn only_a_short_code_is_taken_from_the_service() {
        assert_eq!(parse_answer(201, r#"{"report_id":"r_1"}"#).unwrap(), "r_1");
        assert_eq!(
            parse_answer(429, r#"{"error":"rate_limited"}"#).unwrap_err(),
            "rate_limited"
        );
        assert_eq!(parse_answer(500, "<html>").unwrap_err(), "http_500");
        assert!(parse_answer(200, "{}").is_err());
    }
}
