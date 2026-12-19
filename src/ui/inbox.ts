import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Translate } from "@/i18n";
import type { FlyoutMode, Ring } from "@/ui/preferences";

/** An unread chat as the app lists it (see src-tauri/src/inbox.rs). */
export interface InboxEntry {
  account: string;
  account_name: string;
  thread: string;
  title: string;
  snippet: string;
  picture: string | null;
  /** Time of the last message, milliseconds since 1970. */
  at: number;
  group: boolean;
  /** Whether the chat is unread; the "recent" list holds read chats too. */
  unread: boolean;
}

export interface InboxView {
  entries: InboxEntry[];
  /** Unread chats the entries leave out. */
  more: number;
  /** Diameter of a chat head, in pixels. */
  size: number;
  /** What the flyout lists. */
  mode: FlyoutMode;
  /** The chat heads carry a bubble that brings the window back. */
  launcher: boolean;
  /** The chat last open in the account last shown; null draws the app icon. */
  last: InboxEntry | null;
  ring: Ring;
}

const NO_RING: Ring = {
  enabled: false, width: 3, angle: 135, count: 2,
  colors: [[236, 72, 153], [139, 92, 246], [59, 130, 246]],
};
const EMPTY: InboxView = { entries: [], more: 0, size: 56, mode: "unread", launcher: false, last: null, ring: NO_RING };

function isView(value: unknown): value is InboxView {
  return typeof value === "object" && value !== null && Array.isArray((value as InboxView).entries);
}

/** The unread chats, kept current by the app's `inbox-changed` events. */
export function useInbox(): InboxView {
  const [view, setView] = useState<InboxView>(EMPTY);
  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    void listen<InboxView>("inbox-changed", (event) => {
      if (active && isView(event.payload)) setView(event.payload);
    }).then((remove) => {
      if (active) unlisten = remove;
      else remove();
    });
    void invoke<InboxView>("list_inbox")
      .then((next) => { if (active && isView(next)) setView(next); })
      .catch(() => { /* The next event brings the list. */ });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);
  return view;
}

/** One or two capital letters standing in for a missing picture. */
export function initials(title: string): string {
  const words = title.trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return "";
  const letters = words.length === 1
    ? [Array.from(words[0])[0]]
    : [Array.from(words[0])[0], Array.from(words[words.length - 1])[0]];
  return letters.join("").toUpperCase();
}

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** "now", "5 min", "3 h" or "2 d" for a message sent at `at`. */
export function timeAgo(at: number, now: number, t: Translate): string {
  const age = Math.max(0, now - at);
  if (age < MINUTE) return t("inbox.now");
  if (age < HOUR) return t("inbox.minutes", { n: Math.floor(age / MINUTE) });
  if (age < DAY) return t("inbox.hours", { n: Math.floor(age / HOUR) });
  return t("inbox.days", { n: Math.floor(age / DAY) });
}

/** The name a view shows for a chat. */
export function chatTitle(entry: InboxEntry, t: Translate): string {
  return entry.title.trim() || t("inbox.untitled");
}

/** Which of the accounts' colours marks a chat: stable per account id. */
export function accountHue(account: string): number {
  let hash = 0;
  for (const char of account) hash = (hash * 31 + char.charCodeAt(0)) % 360;
  return hash;
}

/** CSS background of the ring: a solid colour, or colours blended along the chosen angle; null when there is no ring. */
export function ringBackground(ring: Ring): string | null {
  if (!ring.enabled || ring.width <= 0) return null;
  const colors = ring.colors.slice(0, Math.min(Math.max(ring.count, 1), 3))
    .map(([r, g, b]) => `rgb(${r} ${g} ${b})`);
  return colors.length === 1 ? colors[0] : `linear-gradient(${ring.angle}deg, ${colors.join(", ")})`;
}
