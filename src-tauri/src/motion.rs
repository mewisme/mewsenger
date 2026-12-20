//! Whether the app moves things around or only fades them.
//!
//! The user's choice (Settings, "Animations") wins; without one the Windows
//! "Animation effects" switch decides. Local views read the result from the
//! `data-motion` attribute on `<html>` and the page script from
//! `data-mew-motion`, so a choice in the app overrides Windows in both
//! directions.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, EventTarget};

use crate::prefs::{self, Motion};
use crate::shell::LocalKind;

/// What a view needs to show the choice.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct MotionState {
    pub motion: Motion,
    /// No choice was saved, so Windows decides.
    pub follows_system: bool,
}

/// Windows' "Animation effects" switch; true where it cannot be read.
#[cfg(windows)]
pub fn system_animations() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION,
    };
    let mut value: i32 = 1;
    // SAFETY: `value` outlives the call and is the BOOL this action writes.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            &mut value as *mut i32 as *mut core::ffi::c_void,
            0,
        )
    };
    ok == 0 || value != 0
}

#[cfg(not(windows))]
pub fn system_animations() -> bool {
    true
}

/// Waits for the next screen refresh, so a glide steps once per frame.
pub fn next_frame() {
    #[cfg(windows)]
    {
        use std::sync::atomic::{AtomicBool, Ordering};
        // In a remote desktop session DwmFlush can take a hundred milliseconds
        // or more: it is not a frame clock there, so after one slow wait the
        // app paces by the clock instead.
        static SLOW: AtomicBool = AtomicBool::new(false);
        static SLOW_RUN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        if !SLOW.load(Ordering::Relaxed) {
            let started = std::time::Instant::now();
            // SAFETY: no arguments; the call only waits for the compositor.
            let ok = unsafe { windows_sys::Win32::Graphics::Dwm::DwmFlush() } >= 0;
            // Three slow waits in a row, so one hitch on a real display does not count.
            if started.elapsed() > Duration::from_millis(40) {
                if SLOW_RUN.fetch_add(1, Ordering::Relaxed) >= 2 {
                    SLOW.store(true, Ordering::Relaxed);
                }
            } else {
                SLOW_RUN.store(0, Ordering::Relaxed);
            }
            if ok {
                return;
            }
        }
    }
    std::thread::sleep(Duration::from_millis(8));
}

/// The saved choice, or what Windows asks for.
pub fn effective(saved: Option<Motion>, system_on: bool) -> Motion {
    match saved {
        Some(choice) => choice,
        None if system_on => Motion::Full,
        None => Motion::Reduce,
    }
}

/// `"reduce"` or `"full"`, as the page script reads it.
pub fn current_with(saved: Option<Motion>) -> &'static str {
    match effective(saved, system_animations()) {
        Motion::Reduce => "reduce",
        Motion::Full => "full",
    }
}

pub fn current(app: &AppHandle) -> Motion {
    effective(prefs::current(app).motion, system_animations())
}

pub fn state(app: &AppHandle) -> MotionState {
    let saved = prefs::current(app).motion;
    MotionState {
        motion: effective(saved, system_animations()),
        follows_system: saved.is_none(),
    }
}

/// Tells every local view and Messenger page the motion in effect.
pub fn broadcast(app: &AppHandle) {
    let _ = app.emit_filter("motion-changed", state(app), |target| {
        matches!(target, EventTarget::Webview { label } if crate::shell::local_kind(label).is_some())
    });
    prefs::push_to_pages(app, &prefs::current(app));
}

/// Watches what Windows can change behind the app's back.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut last = system_animations();
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let now = system_animations();
            if now != last {
                last = now;
                if prefs::current(&app).motion.is_none() {
                    broadcast(&app);
                }
            }
            crate::accent::refresh(&app);
        }
    });
}

/// The motion in effect, for a local view.
#[tauri::command]
pub fn get_motion(webview: tauri::Webview, app: AppHandle) -> Result<MotionState, String> {
    if !crate::shell::local_webview(
        &webview,
        &[
            LocalKind::Settings,
            LocalKind::Titlebar,
            LocalKind::TabMenu,
            LocalKind::Heads,
            LocalKind::PanelBar,
        ],
    ) {
        return Err("local view required".into());
    }
    Ok(state(&app))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_choice_beats_windows_and_without_one_windows_decides() {
        assert_eq!(effective(None, true), Motion::Full);
        assert_eq!(effective(None, false), Motion::Reduce);
        assert_eq!(effective(Some(Motion::Full), false), Motion::Full);
        assert_eq!(effective(Some(Motion::Reduce), true), Motion::Reduce);
    }
}
