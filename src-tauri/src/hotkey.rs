//! The global key that shows or hides the main window.

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::prefs::Hotkey;

/// Makes `hotkey` the only registered global shortcut. Fails, leaving the
/// old one registered only if the plugin could not tell, when another
/// program holds the key.
pub fn apply(app: &AppHandle, hotkey: Hotkey) -> Result<(), String> {
    let shortcuts = app.global_shortcut();
    shortcuts
        .unregister_all()
        .map_err(|_| "shortcut unavailable".to_string())?;
    let Some(accelerator) = hotkey.accelerator() else {
        return Ok(());
    };
    let shortcut: Shortcut = accelerator
        .parse()
        .map_err(|_| "shortcut unavailable".to_string())?;
    shortcuts
        .on_shortcut(shortcut, |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                crate::desktop::toggle_main(app);
            }
        })
        .map_err(|_| "shortcut unavailable".to_string())
}
