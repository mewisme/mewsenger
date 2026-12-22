use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

/// Colour scheme of the app. Only the scheme is set here: Messenger's own
/// appearance setting then follows it (or not) as it does in any browser.
#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum ThemePref {
    #[default]
    System,
    Dark,
    Light,
}

impl ThemePref {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "system" => Some(Self::System),
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            _ => None,
        }
    }

    /// The window theme to force; none follows the system.
    pub fn window_theme(self) -> Option<tauri::Theme> {
        match self {
            Self::System => None,
            Self::Dark => Some(tauri::Theme::Dark),
            Self::Light => Some(tauri::Theme::Light),
        }
    }
}

/// What the app does about updates by itself.
#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum UpdateMode {
    /// Only when asked.
    Manual,
    /// Looks on start and on schedule, and says when there is one.
    #[default]
    Notify,
    /// Also downloads it, and installs it when the app is closed.
    OnExit,
    /// Also downloads and installs it at once, then restarts.
    Immediate,
}

impl UpdateMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "manual" => Some(Self::Manual),
            "notify" => Some(Self::Notify),
            "on_exit" => Some(Self::OnExit),
            "immediate" => Some(Self::Immediate),
            _ => None,
        }
    }

    /// Whether the app looks for updates by itself.
    pub fn checks(self) -> bool {
        self != Self::Manual
    }

    /// What older preference files said: two switches, one for looking on
    /// start and one for installing.
    fn from_switches(check_on_start: Option<bool>, auto_install: Option<bool>) -> Self {
        if auto_install == Some(true) {
            Self::Immediate
        } else if check_on_start == Some(false) {
            Self::Manual
        } else {
            Self::Notify
        }
    }
}

/// How often to look for an update by itself.
#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum UpdateSchedule {
    Off,
    Hourly,
    Every6Hours,
    Every12Hours,
    #[default]
    Daily,
    Weekly,
    Monthly,
    EvenDays,
    OddDays,
}

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;

impl UpdateSchedule {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "off" => Some(Self::Off),
            "hourly" => Some(Self::Hourly),
            "every_6_hours" => Some(Self::Every6Hours),
            "every_12_hours" => Some(Self::Every12Hours),
            "daily" => Some(Self::Daily),
            "weekly" => Some(Self::Weekly),
            "monthly" => Some(Self::Monthly),
            "even_days" => Some(Self::EvenDays),
            "odd_days" => Some(Self::OddDays),
            _ => None,
        }
    }

    /// Whether a check is due at `now` (Unix seconds, UTC) given when the
    /// last one ran. Day parity schedules check once on each matching day of
    /// the month.
    pub fn due(self, last: Option<u64>, now: u64) -> bool {
        let elapsed = |secs: u64| last.is_none_or(|last| now.saturating_sub(last) >= secs);
        match self {
            Self::Off => false,
            Self::Hourly => elapsed(HOUR),
            Self::Every6Hours => elapsed(6 * HOUR),
            Self::Every12Hours => elapsed(12 * HOUR),
            Self::Daily => elapsed(DAY),
            Self::Weekly => elapsed(7 * DAY),
            Self::Monthly => elapsed(30 * DAY),
            Self::EvenDays | Self::OddDays => {
                let wanted = if self == Self::EvenDays { 0 } else { 1 };
                day_of_month(now / DAY) % 2 == wanted && elapsed(DAY / 2)
            }
        }
    }
}

/// Day of the month (1-31, UTC) of a day count since 1970-01-01.
fn day_of_month(days: u64) -> u64 {
    // Civil-from-days (H. Hinnant): shift the epoch to 0000-03-01.
    let z = days + 719_468;
    let era = z / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    day_of_year - (153 * month_index + 2) / 5 + 1
}

/// Global key that shows or hides the main window.
#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Hotkey {
    #[default]
    Off,
    CtrlShiftM,
    CtrlAltM,
    CtrlShiftSpace,
}

impl Hotkey {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "off" => Some(Self::Off),
            "ctrl_shift_m" => Some(Self::CtrlShiftM),
            "ctrl_alt_m" => Some(Self::CtrlAltM),
            "ctrl_shift_space" => Some(Self::CtrlShiftSpace),
            _ => None,
        }
    }

    /// The key combination, as the shortcut plugin parses it; none when off.
    pub fn accelerator(self) -> Option<&'static str> {
        match self {
            Self::Off => None,
            Self::CtrlShiftM => Some("Ctrl+Shift+M"),
            Self::CtrlAltM => Some("Ctrl+Alt+M"),
            Self::CtrlShiftSpace => Some("Ctrl+Shift+Space"),
        }
    }
}

/// The ring drawn around each chat head: one to three colours, blended along
/// an angle when there is more than one.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(default)]
pub struct Ring {
    pub enabled: bool,
    /// Thickness in pixels.
    pub width: u8,
    /// Direction of the blend in degrees, 0 pointing up and turning clockwise.
    pub angle: u16,
    /// How many of `colors` are used.
    pub count: u8,
    pub colors: [[u8; 3]; 3],
}

impl Default for Ring {
    fn default() -> Self {
        Self {
            enabled: false,
            width: 3,
            angle: 135,
            count: 2,
            colors: [[236, 72, 153], [139, 92, 246], [59, 130, 246]],
        }
    }
}

impl Ring {
    pub const MAX_WIDTH: u8 = 8;

    /// Whether every value is in the range the views can draw.
    pub fn valid(&self) -> bool {
        self.width <= Self::MAX_WIDTH && self.angle < 360 && (1..=3).contains(&self.count)
    }
}

/// How much the app moves; see motion.rs.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    Reduce,
    Full,
}

impl Motion {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "reduce" => Some(Self::Reduce),
            "full" => Some(Self::Full),
            _ => None,
        }
    }
}

/// How long a new message stays beside its chat head.
#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum HeadsBubble {
    /// A few seconds.
    #[default]
    Auto,
    /// Until the head is clicked; only the newest message is kept.
    UntilOpened,
    /// Not at all (the head still shows who wrote).
    Off,
}

impl HeadsBubble {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "until_opened" => Some(Self::UntilOpened),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
}

/// Size of the floating chat heads.
#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum HeadsSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl HeadsSize {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "small" => Some(Self::Small),
            "medium" => Some(Self::Medium),
            "large" => Some(Self::Large),
            _ => None,
        }
    }

    /// Diameter of one bubble, in logical pixels.
    pub fn pixels(self) -> u32 {
        match self {
            Self::Small => 48,
            Self::Medium => 56,
            Self::Large => 64,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(default)]
pub struct Prefs {
    pub theme: ThemePref,
    pub notification_preview: bool,
    /// Do not show others that you are typing.
    pub block_typing: bool,
    /// Draw people's pictures as their initials.
    pub hide_avatars: bool,
    /// Cover names, messages and photos for screens others can see.
    pub redact_mode: bool,
    /// Underline misspelled words in message fields.
    pub spell_check: bool,
    /// While the window is not in front of you, Messenger does not mark
    /// messages as seen.
    pub stay_unseen: bool,
    /// Reload a Messenger page that is stuck or woke from sleep.
    pub auto_recover: bool,
    /// Load the newest messages of the top chats before they are opened.
    pub read_ahead: bool,
    /// Double-click empty space in a message to reply to it.
    pub double_click_reply: bool,
    /// Offer to translate message text with Google Translate; the text is
    /// sent to Google.
    pub translate: bool,
    pub translate_to: crate::translate::Lang,
    /// Let unused tabs, or the whole app when minimized or in the background, give memory back.
    pub trim_idle_memory: bool,
    /// Closing the main window hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    /// Floating bubbles for unread chats while the app is not in front.
    pub chat_heads: bool,
    pub heads_size: HeadsSize,
    pub heads_ring: Ring,
    pub heads_bubble: HeadsBubble,
    /// Animations: `None` follows the Windows setting.
    pub motion: Option<Motion>,
    /// Closing the window leaves chat heads on screen instead of hiding it.
    pub close_to_heads: bool,
    /// The chat panel closes when the user clicks elsewhere.
    pub heads_panel_close_on_blur: bool,
    /// A start comes back to where the app was left: window, chat heads or tray.
    pub restore_last_view: bool,
    pub hotkey: Hotkey,
    /// Where the chat heads were left (physical pixels); not a setting.
    pub heads_pos: Option<(i32, i32)>,
    pub update_mode: UpdateMode,
    pub update_schedule: UpdateSchedule,
    /// Unix seconds of the last automatic check; not a setting.
    pub last_update_check: Option<u64>,
    /// An agent may read app state through the local MCP server.
    pub mcp_read: bool,
    /// An agent may also read chat names and messages (experimental).
    pub mcp_read_messages: bool,
    /// An agent may open chats, switch tabs and change settings.
    pub mcp_act: bool,
    /// An agent may send messages as the user.
    pub mcp_send: bool,
    /// An agent may remove accounts, log out and install updates.
    pub mcp_destructive: bool,
    /// Show a notice every time an agent sends a message.
    pub mcp_send_notice: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: ThemePref::System,
            notification_preview: true,
            block_typing: false,
            hide_avatars: false,
            redact_mode: false,
            spell_check: true,
            stay_unseen: true,
            auto_recover: true,
            read_ahead: false,
            double_click_reply: false,
            translate: false,
            translate_to: crate::translate::Lang::default(),
            trim_idle_memory: true,
            close_to_tray: false,
            chat_heads: false,
            heads_size: HeadsSize::Medium,
            heads_ring: Ring::default(),
            heads_bubble: HeadsBubble::Auto,
            motion: None,
            close_to_heads: false,
            heads_panel_close_on_blur: false,
            restore_last_view: false,
            hotkey: Hotkey::Off,
            heads_pos: None,
            update_mode: UpdateMode::Notify,
            update_schedule: UpdateSchedule::Daily,
            last_update_check: None,
            mcp_read: false,
            mcp_read_messages: false,
            mcp_act: false,
            mcp_send: false,
            mcp_destructive: false,
            mcp_send_notice: true,
        }
    }
}

impl Prefs {
    /// The choices the page script acts on, as the object it reads
    /// (window.__MEW_PREFS); keys follow inject/26-prefs.js.
    pub fn page_json(&self) -> String {
        serde_json::json!({
            "theme": self.theme,
            "blockTyping": self.block_typing,
            "hideAvatars": self.hide_avatars,
            "redactMode": self.redact_mode,
            "spellCheck": self.spell_check,
            "stayUnseen": self.stay_unseen,
            "autoRecover": self.auto_recover,
            "readAhead": self.read_ahead,
            "doubleClickReply": self.double_click_reply,
            "translate": self.translate,
            "translateTo": self.translate_to.code(),
            "motion": crate::motion::current_with(self.motion),
        })
        .to_string()
    }
}

/// Script that gives a page the current choices, before its own scripts run
/// and again after a load (a reload keeps the creation-time script).
pub fn page_script(prefs: &Prefs) -> String {
    format!(
        "window.__MEW_PREFS = {json}; window.__mewApplyPrefs && window.__mewApplyPrefs(window.__MEW_PREFS);",
        json = prefs.page_json()
    )
}

/// Current choices for a script injected into a new page.
pub fn current(app: &AppHandle) -> Prefs {
    app.try_state::<Mutex<Prefs>>()
        .and_then(|state| state.lock().ok().map(|p| *p))
        .unwrap_or_default()
}

/// Gives every open Messenger page the new choices.
pub(crate) fn push_to_pages(app: &AppHandle, prefs: &Prefs) {
    let script = page_script(prefs);
    for (label, webview) in app.webviews() {
        if label.starts_with("messenger-") && crate::accounts::account_of(&label).is_some() {
            let _ = webview.eval(script.as_str());
        }
    }
}

pub fn from_json(text: &str) -> Prefs {
    let Ok(mut prefs) = serde_json::from_str::<Prefs>(text) else {
        return Prefs::default();
    };
    // A file from before the update mode: its two switches decide.
    if let Ok(old) = serde_json::from_str::<serde_json::Value>(text) {
        if old.get("update_mode").is_none() {
            prefs.update_mode = UpdateMode::from_switches(
                old.get("check_on_start").and_then(|v| v.as_bool()),
                old.get("auto_install").and_then(|v| v.as_bool()),
            );
        }
    }
    prefs
}

fn path(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("preferences.json"))
}

pub fn load(app: &AppHandle) -> Prefs {
    path(app)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|text| from_json(&text))
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, prefs: &Prefs) -> std::io::Result<()> {
    let target = path(app).ok_or_else(|| std::io::Error::other("config directory unavailable"))?;
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = target.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(prefs)?)?;
    std::fs::rename(&tmp, &target)
}

pub fn apply(mut prefs: Prefs, key: &str, value: bool) -> Result<Prefs, String> {
    match key {
        "notification_preview" => prefs.notification_preview = value,
        "block_typing" => prefs.block_typing = value,
        "hide_avatars" => prefs.hide_avatars = value,
        "redact_mode" => prefs.redact_mode = value,
        "spell_check" => prefs.spell_check = value,
        "stay_unseen" => prefs.stay_unseen = value,
        "auto_recover" => prefs.auto_recover = value,
        "read_ahead" => prefs.read_ahead = value,
        "double_click_reply" => prefs.double_click_reply = value,
        "translate" => prefs.translate = value,
        "trim_idle_memory" => prefs.trim_idle_memory = value,
        "close_to_tray" => prefs.close_to_tray = value,
        "chat_heads" => prefs.chat_heads = value,
        "close_to_heads" => prefs.close_to_heads = value,
        "heads_panel_close_on_blur" => prefs.heads_panel_close_on_blur = value,
        "restore_last_view" => prefs.restore_last_view = value,
        "mcp_read" => prefs.mcp_read = value,
        "mcp_read_messages" => prefs.mcp_read_messages = value,
        "mcp_act" => prefs.mcp_act = value,
        "mcp_send" => prefs.mcp_send = value,
        "mcp_destructive" => prefs.mcp_destructive = value,
        "mcp_send_notice" => prefs.mcp_send_notice = value,
        _ => return Err("unknown preference".into()),
    }
    Ok(prefs)
}

pub fn set(app: &AppHandle, key: &str, value: bool) -> Result<Prefs, String> {
    let state = app.state::<Mutex<Prefs>>();
    let mut guard = state.lock().map_err(|_| "preferences unavailable")?;
    let next = apply(*guard, key, value)?;
    save(app, &next).map_err(|error| {
        log::warn!("could not save preferences: {error}");
        "could not save preferences".to_string()
    })?;
    *guard = next;
    log::info!("preference {key} = {value}");
    drop(guard);
    let _ = app.emit_to("settings", "prefs-changed", next);
    crate::mcp::publish(crate::mcp::Event::Preferences);
    push_to_pages(app, &next);
    if key == "trim_idle_memory" {
        crate::shell::sync_tabs(app, || {});
    }
    if key == "chat_heads" {
        crate::inbox::sync_heads(app);
    }
    if key.starts_with("mcp_") {
        crate::mcp::sync(app);
    }
    Ok(next)
}

/// Sets a preference that is one of a few named values: "hotkey", "heads_size",
/// "translate_to", "heads_bubble" or "motion" ("system" follows Windows).
pub fn set_choice(app: &AppHandle, key: &str, value: &str) -> Result<Prefs, String> {
    let state = app.state::<Mutex<Prefs>>();
    let mut guard = state.lock().map_err(|_| "preferences unavailable")?;
    let mut next = *guard;
    match key {
        "hotkey" => next.hotkey = Hotkey::parse(value).ok_or("unknown shortcut")?,
        "heads_size" => next.heads_size = HeadsSize::parse(value).ok_or("unknown size")?,
        "translate_to" => {
            next.translate_to = crate::translate::Lang::parse(value).ok_or("unknown language")?
        }
        "update_mode" => {
            next.update_mode = UpdateMode::parse(value).ok_or("unknown update mode")?
        }
        "heads_bubble" => next.heads_bubble = HeadsBubble::parse(value).ok_or("unknown bubble")?,
        "motion" => {
            next.motion = match value {
                "system" => None,
                other => Some(Motion::parse(other).ok_or("unknown motion")?),
            }
        }
        _ => return Err("unknown preference".into()),
    }
    // A key another program holds is refused before anything is saved.
    if key == "hotkey" {
        crate::hotkey::apply(app, next.hotkey)?;
    }
    save(app, &next).map_err(|error| {
        log::warn!("could not save preferences: {error}");
        "could not save preferences".to_string()
    })?;
    *guard = next;
    log::info!("preference {key} = {value}");
    drop(guard);
    let _ = app.emit_to("settings", "prefs-changed", next);
    crate::mcp::publish(crate::mcp::Event::Preferences);
    if key == "heads_size" || key == "heads_bubble" {
        crate::inbox::changed(app);
    }
    if key == "translate_to" {
        push_to_pages(app, &next);
    }
    if key == "motion" {
        crate::motion::broadcast(app);
    }
    Ok(next)
}

/// Saves the look of the chat heads' ring.
pub fn set_ring(app: &AppHandle, ring: Ring) -> Result<Prefs, String> {
    if !ring.valid() {
        return Err("invalid ring".into());
    }
    let state = app.state::<Mutex<Prefs>>();
    let mut guard = state.lock().map_err(|_| "preferences unavailable")?;
    let mut next = *guard;
    next.heads_ring = ring;
    save(app, &next).map_err(|error| {
        log::warn!("could not save preferences: {error}");
        "could not save preferences".to_string()
    })?;
    *guard = next;
    log::info!("preference heads_ring changed");
    drop(guard);
    let _ = app.emit_to("settings", "prefs-changed", next);
    crate::mcp::publish(crate::mcp::Event::Preferences);
    crate::inbox::changed(app);
    Ok(next)
}

#[tauri::command]
pub fn set_heads_ring(
    app: AppHandle,
    webview: tauri::Webview,
    ring: Ring,
) -> Result<Prefs, String> {
    if !trusted_settings_view(&webview) {
        return Err("settings view required".into());
    }
    set_ring(&app, ring)
}

#[tauri::command]
pub fn set_choice_preference(
    app: AppHandle,
    webview: tauri::Webview,
    key: String,
    value: String,
) -> Result<Prefs, String> {
    if !trusted_settings_view(&webview) {
        return Err("settings view required".into());
    }
    set_choice(&app, &key, &value)
}

/// Remembers where the chat heads were left.
pub fn set_heads_pos(app: &AppHandle, place: (i32, i32)) -> Result<(), String> {
    let state = app.state::<Mutex<Prefs>>();
    let mut guard = state.lock().map_err(|_| "preferences unavailable")?;
    let mut next = *guard;
    next.heads_pos = Some(place);
    save(app, &next).map_err(|error| error.to_string())?;
    *guard = next;
    Ok(())
}

/// Applies the saved colour scheme to every window and view.
pub fn apply_theme(app: &AppHandle, theme: ThemePref) {
    app.set_theme(theme.window_theme());
    for webview in app.webviews().values() {
        apply_webview_theme(webview, theme);
    }
}

/// Tells a page which scheme `prefers-color-scheme` reports. The window theme
/// alone does not reach a WebView2 page, so Messenger would keep the old
/// look after a switch.
#[cfg(windows)]
pub fn apply_webview_theme(webview: &tauri::Webview, theme: ThemePref) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_13, COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
        COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK, COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
    };
    use windows::core::Interface;
    let scheme = match theme {
        ThemePref::System => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
        ThemePref::Dark => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
        ThemePref::Light => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
    };
    let _ = webview.with_webview(move |platform| unsafe {
        if let Ok(core) = platform.controller().CoreWebView2() {
            if let Ok(core) = core.cast::<ICoreWebView2_13>() {
                if let Ok(profile) = core.Profile() {
                    let _ = profile.SetPreferredColorScheme(scheme);
                }
            }
        }
    });
}

#[cfg(not(windows))]
pub fn apply_webview_theme(_webview: &tauri::Webview, _theme: ThemePref) {}

pub fn set_theme(app: &AppHandle, value: &str) -> Result<Prefs, String> {
    let theme = ThemePref::parse(value).ok_or("unknown theme")?;
    let state = app.state::<Mutex<Prefs>>();
    let mut guard = state.lock().map_err(|_| "preferences unavailable")?;
    let mut next = *guard;
    next.theme = theme;
    save(app, &next).map_err(|error| {
        log::warn!("could not save preferences: {error}");
        "could not save preferences".to_string()
    })?;
    *guard = next;
    drop(guard);
    apply_theme(app, theme);
    let _ = app.emit_to("settings", "prefs-changed", next);
    crate::mcp::publish(crate::mcp::Event::Preferences);
    push_to_pages(app, &next);
    Ok(next)
}

/// Saves how often updates are checked for by themselves.
pub fn set_schedule(app: &AppHandle, value: &str) -> Result<Prefs, String> {
    let schedule = UpdateSchedule::parse(value).ok_or("unknown schedule")?;
    let state = app.state::<Mutex<Prefs>>();
    let mut guard = state.lock().map_err(|_| "preferences unavailable")?;
    let mut next = *guard;
    next.update_schedule = schedule;
    save(app, &next).map_err(|error| {
        log::warn!("could not save preferences: {error}");
        "could not save preferences".to_string()
    })?;
    *guard = next;
    drop(guard);
    let _ = app.emit_to("settings", "prefs-changed", next);
    crate::mcp::publish(crate::mcp::Event::Preferences);
    Ok(next)
}

/// Remembers when an automatic update check ran.
pub fn record_update_check(app: &AppHandle, now: u64) {
    let state = app.state::<Mutex<Prefs>>();
    let Ok(mut guard) = state.lock() else { return };
    let mut next = *guard;
    next.last_update_check = Some(now);
    if let Err(error) = save(app, &next) {
        log::warn!("could not save preferences: {error}");
        return;
    }
    *guard = next;
}

fn trusted_settings_view(webview: &tauri::Webview) -> bool {
    webview.label() == "settings"
        && webview
            .url()
            .is_ok_and(|url| crate::shell::local_asset_url(&url))
}

#[tauri::command]
pub fn get_preferences(
    webview: tauri::Webview,
    state: tauri::State<'_, Mutex<Prefs>>,
) -> Result<Prefs, String> {
    if !trusted_settings_view(&webview) {
        return Err("settings view required".into());
    }
    state
        .lock()
        .map(|p| *p)
        .map_err(|_| "preferences unavailable".into())
}

#[tauri::command]
pub fn set_preference(
    app: AppHandle,
    webview: tauri::Webview,
    key: String,
    value: bool,
) -> Result<Prefs, String> {
    if !trusted_settings_view(&webview) {
        return Err("settings view required".into());
    }
    set(&app, &key, value)
}

#[tauri::command]
pub fn set_theme_preference(
    app: AppHandle,
    webview: tauri::Webview,
    value: String,
) -> Result<Prefs, String> {
    if !trusted_settings_view(&webview) {
        return Err("settings view required".into());
    }
    set_theme(&app, &value)
}

#[tauri::command]
pub fn set_update_schedule(
    app: AppHandle,
    webview: tauri::Webview,
    value: String,
) -> Result<Prefs, String> {
    if !trusted_settings_view(&webview) {
        return Err("settings view required".into());
    }
    set_schedule(&app, &value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000; // 2027-01-15 08:00:00 UTC, an odd day of the month

    #[test]
    fn day_of_month_matches_known_dates() {
        assert_eq!(day_of_month(0), 1); // 1970-01-01
        assert_eq!(day_of_month(59), 1); // 1970-03-01
        assert_eq!(day_of_month(58), 28); // 1970-02-28
        assert_eq!(day_of_month(NOW / DAY), 15);
        assert_eq!(day_of_month(11_016), 29); // 2000-02-29
    }

    #[test]
    fn interval_schedules_wait_for_their_period() {
        assert!(UpdateSchedule::Daily.due(None, NOW));
        assert!(!UpdateSchedule::Off.due(None, NOW));
        assert!(!UpdateSchedule::Hourly.due(Some(NOW - 3599), NOW));
        assert!(UpdateSchedule::Hourly.due(Some(NOW - 3600), NOW));
        assert!(!UpdateSchedule::Every12Hours.due(Some(NOW - 11 * HOUR), NOW));
        assert!(UpdateSchedule::Every12Hours.due(Some(NOW - 12 * HOUR), NOW));
        assert!(!UpdateSchedule::Weekly.due(Some(NOW - 6 * DAY), NOW));
        assert!(UpdateSchedule::Monthly.due(Some(NOW - 30 * DAY), NOW));
        // A clock set back never makes a check due by itself.
        assert!(!UpdateSchedule::Daily.due(Some(NOW + DAY), NOW));
    }

    #[test]
    fn day_parity_schedules_check_once_on_matching_days() {
        assert!(UpdateSchedule::OddDays.due(None, NOW));
        assert!(!UpdateSchedule::EvenDays.due(None, NOW));
        assert!(!UpdateSchedule::OddDays.due(Some(NOW - HOUR), NOW));
        assert!(UpdateSchedule::OddDays.due(Some(NOW - 2 * DAY), NOW));
        assert!(UpdateSchedule::EvenDays.due(Some(NOW - DAY), NOW + DAY));
    }

    #[test]
    fn schedule_parses_known_names_and_defaults_to_daily() {
        assert_eq!(
            UpdateSchedule::parse("every_6_hours"),
            Some(UpdateSchedule::Every6Hours)
        );
        assert_eq!(UpdateSchedule::parse("sometimes"), None);
        assert_eq!(from_json("{}").update_schedule, UpdateSchedule::Daily);
        assert_eq!(
            from_json("{\"update_schedule\":\"odd_days\"}").update_schedule,
            UpdateSchedule::OddDays
        );
        assert_eq!(
            from_json("{\"update_schedule\":\"nope\"}").update_schedule,
            UpdateSchedule::Daily
        );
        let prefs = from_json("{}");
        assert!(!prefs.close_to_tray);
        assert_eq!(prefs.update_mode, UpdateMode::Notify);
    }

    #[test]
    fn the_update_mode_comes_from_the_old_switches_until_it_is_chosen() {
        let mode = |json: &str| from_json(json).update_mode;
        assert_eq!(mode("{}"), UpdateMode::Notify);
        assert_eq!(mode("{\"auto_install\":true}"), UpdateMode::Immediate);
        assert_eq!(mode("{\"check_on_start\":false}"), UpdateMode::Manual);
        assert_eq!(
            mode("{\"check_on_start\":false,\"auto_install\":true}"),
            UpdateMode::Immediate
        );
        assert_eq!(
            mode("{\"update_mode\":\"on_exit\",\"auto_install\":true}"),
            UpdateMode::OnExit
        );
        assert_eq!(UpdateMode::parse("sometimes"), None);
        assert!(!UpdateMode::Manual.checks() && UpdateMode::OnExit.checks());
    }

    #[test]
    fn theme_is_system_unless_chosen_and_only_known_names_parse() {
        assert_eq!(from_json("{}").theme, ThemePref::System);
        assert_eq!(from_json("{\"theme\":\"dark\"}").theme, ThemePref::Dark);
        assert_eq!(from_json("{\"theme\":\"sepia\"}").theme, ThemePref::System);
        assert_eq!(ThemePref::parse("light"), Some(ThemePref::Light));
        assert_eq!(ThemePref::parse("Light"), None);
        assert_eq!(ThemePref::System.window_theme(), None);
        assert_eq!(ThemePref::Dark.window_theme(), Some(tauri::Theme::Dark));
    }

    #[test]
    fn missing_or_broken_files_keep_previews_on() {
        assert!(from_json("").notification_preview);
        assert!(from_json("not json").notification_preview);
        assert!(from_json("{}").notification_preview);
    }

    #[test]
    fn unknown_preference_is_rejected_and_known_one_applies() {
        assert_eq!(
            apply(Prefs::default(), "autostart", true).err().as_deref(),
            Some("unknown preference")
        );
        assert!(
            !apply(Prefs::default(), "notification_preview", false)
                .unwrap()
                .notification_preview
        );
    }

    #[test]
    fn page_gets_every_choice_under_the_names_the_script_reads() {
        let prefs = Prefs {
            block_typing: true,
            spell_check: false,
            ..Prefs::default()
        };
        let value: serde_json::Value = serde_json::from_str(&prefs.page_json()).unwrap();
        assert_eq!(value["blockTyping"], true);
        assert_eq!(value["spellCheck"], false);
        assert_eq!(value["autoRecover"], true);
        assert_eq!(value["readAhead"], false);
        assert_eq!(value["stayUnseen"], true);
        assert_eq!(value["translate"], false);
        assert_eq!(value["translateTo"], "en");
        assert_eq!(
            value["motion"]
                .as_str()
                .map(|m| m == "full" || m == "reduce"),
            Some(true)
        );
        assert_eq!(value.as_object().unwrap().len(), 12);
        assert_eq!(value["theme"], "system");
        assert!(page_script(&prefs).starts_with("window.__MEW_PREFS = {"));
    }

    #[test]
    fn named_choices_parse_and_reject_unknown_values() {
        assert_eq!(Hotkey::parse("ctrl_shift_m"), Some(Hotkey::CtrlShiftM));
        assert_eq!(Hotkey::parse("Ctrl+M"), None);
        assert_eq!(Hotkey::Off.accelerator(), None);
        for hotkey in [Hotkey::CtrlShiftM, Hotkey::CtrlAltM, Hotkey::CtrlShiftSpace] {
            assert!(hotkey.accelerator().is_some_and(|key| key.contains('+')));
        }
        assert_eq!(HeadsSize::parse("large").map(HeadsSize::pixels), Some(64));
        assert_eq!(HeadsSize::parse("huge"), None);
        assert!(HeadsSize::Small.pixels() < HeadsSize::Medium.pixels());
    }

    #[test]
    fn a_ring_outside_the_drawable_range_is_refused() {
        assert!(Ring::default().valid());
        assert!(!Ring {
            width: 9,
            ..Ring::default()
        }
        .valid());
        assert!(!Ring {
            angle: 360,
            ..Ring::default()
        }
        .valid());
        assert!(!Ring {
            count: 0,
            ..Ring::default()
        }
        .valid());
        assert!(!Ring {
            count: 4,
            ..Ring::default()
        }
        .valid());
    }

    #[test]
    fn older_preference_files_get_the_new_defaults() {
        let prefs = from_json("{\"close_to_tray\":true}");
        assert!(prefs.stay_unseen);
        assert_eq!(prefs.hotkey, Hotkey::Off);
        assert_eq!(prefs.heads_size, HeadsSize::Medium);
    }

    #[test]
    fn stored_choice_is_honored() {
        assert!(!from_json("{\"notification_preview\":false}").notification_preview);
    }
}
