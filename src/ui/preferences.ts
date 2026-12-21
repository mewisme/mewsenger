export type Theme = "system" | "dark" | "light";

export const UPDATE_SCHEDULES = [
  "off", "hourly", "every_6_hours", "every_12_hours", "daily", "weekly", "monthly", "even_days", "odd_days",
] as const;
export type UpdateSchedule = typeof UPDATE_SCHEDULES[number];

export const UPDATE_MODES = ["manual", "notify", "on_exit", "immediate"] as const;
export type UpdateMode = typeof UPDATE_MODES[number];

export const HOTKEYS = ["off", "ctrl_shift_m", "ctrl_alt_m", "ctrl_shift_space"] as const;
export type Hotkey = typeof HOTKEYS[number];
export const MOTIONS = ["reduce", "full"] as const;
export type MotionChoice = typeof MOTIONS[number];
export const HEADS_BUBBLES = ["auto", "until_opened", "off"] as const;
export type HeadsBubbleChoice = typeof HEADS_BUBBLES[number];
export const HEADS_SIZES = ["small", "medium", "large"] as const;
export type HeadsSize = typeof HEADS_SIZES[number];
/** Target languages for translating messages; the same list as LANGS in translate.rs. */
export const TRANSLATE_LANGS = [
  "en", "vi", "es", "fr", "de", "it", "pt", "ru", "ja", "ko", "zh-CN", "zh-TW", "th", "id",
  "ar", "hi", "tr", "nl", "pl", "uk",
] as const;
export type TranslateLang = typeof TRANSLATE_LANGS[number];

/** The ring around each chat head: one to three colours blended along an angle. */
export interface Ring {
  enabled: boolean;
  /** Thickness in pixels, 0 to 8. */
  width: number;
  /** Direction of the blend in degrees, 0 pointing up and turning clockwise. */
  angle: number;
  /** How many of `colors` are used, 1 to 3. */
  count: number;
  colors: [[number, number, number], [number, number, number], [number, number, number]];
}

export interface Preferences {
  theme: Theme;
  notification_preview: boolean;
  block_typing: boolean;
  hide_avatars: boolean;
  redact_mode: boolean;
  spell_check: boolean;
  stay_unseen: boolean;
  auto_recover: boolean;
  read_ahead: boolean;
  double_click_reply: boolean;
  translate: boolean;
  translate_to: TranslateLang;
  trim_idle_memory: boolean;
  close_to_tray: boolean;
  chat_heads: boolean;
  heads_size: HeadsSize;
  heads_ring: Ring;
  heads_bubble: HeadsBubbleChoice;
  /** Null follows the Windows animation setting. */
  motion: MotionChoice | null;
  close_to_heads: boolean;
  heads_panel_close_on_blur: boolean;
  restore_last_view: boolean;
  hotkey: Hotkey;
  update_mode: UpdateMode;
  mcp_read: boolean;
  mcp_read_messages: boolean;
  mcp_act: boolean;
  mcp_send: boolean;
  mcp_destructive: boolean;
  mcp_send_notice: boolean;
  update_schedule: UpdateSchedule;
}

export type BoolPreference = {
  [K in keyof Preferences]: Preferences[K] extends boolean ? K : never;
}[keyof Preferences];

/** What the section components need from the settings screen. */
export interface PreferenceControls {
  /** Null until the backend has answered. */
  prefs: Preferences | null;
  setPreference: (key: BoolPreference, value: boolean) => void;
  setSchedule: (value: UpdateSchedule) => void;
  /** Saves a preference that is one of a few named values. */
  setChoice: (key: "hotkey" | "heads_size" | "translate_to" | "motion" | "heads_bubble" | "update_mode", value: string) => void;
  setRing: (ring: Ring) => void;
}
