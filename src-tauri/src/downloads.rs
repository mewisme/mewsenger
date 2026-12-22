use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::Serialize;
use tauri::{webview::DownloadEvent, AppHandle, Manager, Runtime, Webview};

#[derive(Clone, Serialize, PartialEq, Debug)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DownloadStatus {
    Downloading { file_name: String },
    Done { file_name: String },
    Failed { file_name: String },
}

/// Rust-only record of the most recent download. The full path never reaches
/// a webview; the UI only sees the file name.
#[derive(Default)]
pub struct DownloadState {
    pending_name: Option<String>,
    last_path: Option<PathBuf>,
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into())
}

fn requested(state: &mut DownloadState, destination: &Path) -> DownloadStatus {
    let name = file_name(destination);
    state.pending_name = Some(name.clone());
    DownloadStatus::Downloading { file_name: name }
}

fn finished(state: &mut DownloadState, path: Option<PathBuf>, success: bool) -> DownloadStatus {
    let name = path
        .as_deref()
        .map(file_name)
        .or_else(|| state.pending_name.take())
        .unwrap_or_else(|| "file".into());
    state.pending_name = None;
    if success {
        if let Some(path) = path {
            state.last_path = Some(path);
        }
        DownloadStatus::Done { file_name: name }
    } else {
        crate::telemetry::record(
            crate::telemetry::Event::failure("action.failed").feature("download"),
        );
        DownloadStatus::Failed { file_name: name }
    }
}

fn publish<R: Runtime>(app: &AppHandle<R>, status: &DownloadStatus) {
    // The file's name is the user's; only how it went is kept.
    log::info!(
        "download {}",
        match status {
            DownloadStatus::Downloading { .. } => "started",
            DownloadStatus::Done { .. } => "finished",
            DownloadStatus::Failed { .. } => "failed",
        }
    );
    crate::shell::emit_chrome(app, "download-status", status);
}

/// Shared download policy: allow the download to the default location and tell
/// the local status bar. WebView2 reports no byte progress, so none is shown.
pub fn handler<R: Runtime>(
    app: AppHandle<R>,
) -> impl Fn(Webview<R>, DownloadEvent<'_>) -> bool + Send + Sync + 'static {
    move |_, event| {
        let Some(state) = app.try_state::<Mutex<DownloadState>>() else {
            return true;
        };
        let status = match event {
            DownloadEvent::Requested { destination, .. } => state
                .lock()
                .ok()
                .map(|mut guard| requested(&mut guard, destination)),
            DownloadEvent::Finished { path, success, .. } => state
                .lock()
                .ok()
                .map(|mut guard| finished(&mut guard, path, success)),
            _ => None,
        };
        if let Some(status) = status {
            publish(&app, &status);
        }
        true
    }
}

fn last_existing(state: &Mutex<DownloadState>) -> Result<PathBuf, String> {
    state
        .lock()
        .map_err(|_| "download state unavailable")?
        .last_path
        .clone()
        .filter(|path| path.exists())
        .ok_or_else(|| "no downloaded file".to_string())
}

/// The name (never the path) of the newest download that is still on disk.
pub fn last_file_name(app: &AppHandle) -> Option<String> {
    let state = app.try_state::<Mutex<DownloadState>>()?;
    last_existing(&state).ok().map(|path| file_name(&path))
}

/// Shows the newest download in Explorer.
pub fn reveal_last(app: &AppHandle) -> Result<(), String> {
    let state = app
        .try_state::<Mutex<DownloadState>>()
        .ok_or("download state unavailable")?;
    tauri_plugin_opener::reveal_item_in_dir(last_existing(&state)?)
        .map_err(|_| "could not show the file".into())
}

/// A file bigger than this, or a download that takes longer, is given up.
const MAX_DOWNLOAD_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_DOWNLOAD_TIME: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// Only files on Facebook's CDNs, over https, may be fetched for the page.
fn cdn_url(text: &str) -> Option<url::Url> {
    let url = url::Url::parse(text).ok()?;
    let host = url.host_str()?;
    (url.scheme() == "https"
        && (host.ends_with(".fbcdn.net") || host == "cdn.fbsbx.com")
        && url.port().is_none())
    .then_some(url)
}

/// A file name the page suggested, kept to one path component Windows accepts.
fn safe_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let cleaned = cleaned
        .trim()
        .trim_matches('.')
        .chars()
        .take(120)
        .collect::<String>();
    if cleaned.is_empty() {
        "download".into()
    } else {
        cleaned
    }
}

/// Asks where to save (the downloads folder first), then fetches the file.
/// The CDN serves it without cookies; the progress shows as any download.
pub fn save_cdn_file(app: &AppHandle, url: &str, name: &str) -> Result<(), String> {
    let url = cdn_url(url).ok_or("not a file on the CDN")?;
    let name = safe_file_name(name);
    let app = app.clone();
    std::thread::spawn(move || {
        let mut dialog = rfd::FileDialog::new().set_file_name(name.as_str());
        if let Ok(dir) = app.path().download_dir() {
            dialog = dialog.set_directory(dir);
        }
        if let Some(main) = app.get_window("main") {
            dialog = dialog.set_parent(&main);
        }
        let Some(path) = dialog.save_file() else {
            return;
        };
        tauri::async_runtime::spawn(async move {
            let Some(state) = app.try_state::<Mutex<DownloadState>>() else {
                return;
            };
            let begun = state
                .lock()
                .ok()
                .map(|mut guard| requested(&mut guard, &path));
            if let Some(status) = begun {
                publish(&app, &status);
            }
            let ok = fetch_to(url, &path)
                .await
                .inspect_err(|error| log::warn!("could not save a file: {error}"))
                .is_ok();
            let ended = state
                .lock()
                .ok()
                .map(|mut guard| finished(&mut guard, Some(path), ok));
            if let Some(status) = ended {
                publish(&app, &status);
            }
        });
    });
    Ok(())
}

async fn fetch_to(url: url::Url, path: &Path) -> Result<(), String> {
    use std::io::Write;
    // A redirect may only lead to another file on the CDNs, not anywhere else.
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(MAX_DOWNLOAD_TIME)
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if cdn_url(attempt.url().as_str()).is_some() && attempt.previous().len() < 5 {
                attempt.follow()
            } else {
                attempt.error("redirect off the CDN")
            }
        }))
        .build()
        .map_err(|e| e.to_string())?;
    let mut response = client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    // Written beside the target and moved over it at the end, so a failed
    // download never costs the file the user agreed to replace.
    let mut partial = path.as_os_str().to_owned();
    partial.push(".part");
    let partial = PathBuf::from(partial);
    if response
        .content_length()
        .is_some_and(|n| n > MAX_DOWNLOAD_BYTES)
    {
        return Err("file too large".into());
    }
    let written = async {
        let mut total: u64 = 0;
        let mut file = std::fs::File::create(&partial).map_err(|e| e.to_string())?;
        while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
            total += chunk.len() as u64;
            if total > MAX_DOWNLOAD_BYTES {
                return Err("file too large".to_string());
            }
            file.write_all(&chunk).map_err(|e| e.to_string())?;
        }
        file.flush().map_err(|e| e.to_string())
    }
    .await;
    match written.and_then(|()| std::fs::rename(&partial, path).map_err(|e| e.to_string())) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = std::fs::remove_file(&partial);
            Err(error)
        }
    }
}

#[tauri::command]
pub fn reveal_last_download(webview: Webview, app: AppHandle) -> Result<(), String> {
    if !crate::shell::local_webview(&webview, &[crate::shell::LocalKind::Titlebar]) {
        return Err("title bar required".into());
    }
    reveal_last(&app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_files_on_the_cdn_may_be_fetched() {
        assert!(cdn_url("https://scontent-x.xx.fbcdn.net/v/a.pdf?oh=1").is_some());
        assert!(cdn_url("https://cdn.fbsbx.com/v/t59/a.docx/b.docx?oh=1").is_some());
        assert!(cdn_url("https://evil.fbsbx.com/a").is_none());
        assert!(cdn_url("http://scontent-x.xx.fbcdn.net/a.pdf").is_none());
        assert!(cdn_url("https://fbcdn.net.evil.com/a.pdf").is_none());
        assert!(cdn_url("https://evil.com/.fbcdn.net").is_none());
        assert!(cdn_url("https://scontent.fbcdn.net:8443/a.pdf").is_none());
    }

    #[test]
    fn a_suggested_name_is_one_safe_component() {
        assert_eq!(safe_file_name("..\\..\\x:y?.txt"), "_.._x_y_.txt");
        assert_eq!(safe_file_name("  . "), "download");
        assert_eq!(safe_file_name("a/b.pdf"), "a_b.pdf");
    }

    #[test]
    fn request_reports_only_the_file_name() {
        let mut state = DownloadState::default();
        let status = requested(&mut state, Path::new("C:/Users/me/Downloads/report.pdf"));
        assert_eq!(
            status,
            DownloadStatus::Downloading {
                file_name: "report.pdf".into()
            }
        );
    }

    #[test]
    fn success_remembers_the_path_for_reveal_without_exposing_it() {
        let mut state = DownloadState::default();
        requested(&mut state, Path::new("/tmp/a.zip"));
        let done = finished(&mut state, Some(PathBuf::from("/tmp/a.zip")), true);
        assert_eq!(
            done,
            DownloadStatus::Done {
                file_name: "a.zip".into()
            }
        );
        assert_eq!(state.last_path, Some(PathBuf::from("/tmp/a.zip")));
    }

    #[test]
    fn failure_keeps_the_previous_reveal_target_and_uses_the_requested_name() {
        let mut state = DownloadState {
            last_path: Some(PathBuf::from("/tmp/old.txt")),
            ..Default::default()
        };
        requested(&mut state, Path::new("/tmp/new.bin"));
        let failed = finished(&mut state, None, false);
        assert_eq!(
            failed,
            DownloadStatus::Failed {
                file_name: "new.bin".into()
            }
        );
        assert_eq!(state.last_path, Some(PathBuf::from("/tmp/old.txt")));
    }
}
