export type Theme = "system" | "dark" | "light";

export const UPDATE_SCHEDULES = [
  "off", "hourly", "every_6_hours", "every_12_hours", "daily", "weekly", "monthly", "even_days", "odd_days",
] as const;
export type UpdateSchedule = typeof UPDATE_SCHEDULES[number];

export const HOTKEYS = ["off", "ctrl_shift_m", "ctrl_alt_m", "ctrl_shift_space"] as const;
export type Hotkey = typeof HOTKEYS[number];
export const HEADS_SIZES = ["small", "medium", "large"] as const;
export type HeadsSize = typeof HEADS_SIZES[number];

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
  trim_idle_memory: boolean;
  close_to_tray: boolean;
  flyout_on_tray_click: boolean;
  chat_heads: boolean;
  heads_size: HeadsSize;
  hotkey: Hotkey;
  check_on_start: boolean;
  auto_install: boolean;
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
  setChoice: (key: "hotkey" | "heads_size", value: string) => void;
}
