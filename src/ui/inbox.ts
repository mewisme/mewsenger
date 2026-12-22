import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { invoke } from "@/lib/ipc";
import { listen } from "@tauri-apps/api/event";
import type { Translate } from "@/i18n";
import type { Ring } from "@/ui/preferences";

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
  /** Messages from others after the read mark; null when the page could not count. */
  unread_count: number | null;
  /** For a group, who wrote the newest unread message. */
  sender: { name: string; picture: string | null } | null;
}

type Rgb = [number, number, number];

/** The colours of a count: the Windows accent, and the digits on it. */
export interface BadgeColors {
  background: Rgb;
  text: Rgb;
}

export interface InboxView {
  entries: InboxEntry[];
  /** Unread chats the entries leave out. */
  more: number;
  /** Diameter of a chat head, in pixels. */
  size: number;
  /** The chat heads carry a bubble that brings the window back. */
  launcher: boolean;
  /** The chat last open in the account last shown; null draws the app icon. */
  last: InboxEntry | null;
  ring: Ring;
  badge: BadgeColors;
  bubble: HeadsBubble;
  /** The chat open in the panel, as [account, thread]. */
  panel: [string, string] | null;
  /** The chat whose new message is shown beside its head; `width` 0 means no bubble. */
  peek: Peek | null;
}

export type HeadsBubble = "auto" | "until_opened" | "off";

export interface Peek {
  account: string;
  thread: string;
  /** Top of the bubble in the window, in pixels. */
  top: number;
  width: number;
  /** The side of the window the bubble is on. */
  side: "left" | "right";
}

const NO_RING: Ring = {
  enabled: false, width: 3, angle: 135, count: 2,
  colors: [[236, 72, 153], [139, 92, 246], [59, 130, 246]],
};
const EMPTY: InboxView = {
  entries: [], more: 0, size: 56, launcher: false, last: null, ring: NO_RING,
  badge: { background: [213, 35, 49], text: [255, 255, 255] },
  bubble: "auto", peek: null, panel: null,
};

const PREVIEW_PIECE = /\p{RI}{2}|\p{Extended_Pictographic}[\uFE0F\u{1F3FB}-\u{1F3FF}]?(?:\u200D\p{Extended_Pictographic}[\uFE0F\u{1F3FB}-\u{1F3FF}]?)*|\P{M}\p{M}*/gu;

/** A message as the bubble shows it: white space made single, and at most `max` characters (an emoji or a letter with its accents is one) followed by "…". */
export function clipPreview(text: string, max = 100): string {
  const flat = text.replace(/\s+/g, " ").trim();
  const pieces = flat.match(PREVIEW_PIECE) ?? [];
  return pieces.length > max ? `${pieces.slice(0, max).join("")}…` : flat;
}

/** "1" to "9", then "9+"; the same cap as the taskbar badge. */
export function badgeLabel(count: number): string {
  return count >= 10 ? "9+" : String(count);
}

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

/** Whether a value from the app is a complete ring. */
export function isRing(value: unknown): value is Ring {
  if (typeof value !== "object" || value === null) return false;
  const ring = value as Record<string, unknown>;
  return typeof ring.enabled === "boolean" && typeof ring.width === "number" &&
    typeof ring.angle === "number" && typeof ring.count === "number" &&
    Array.isArray(ring.colors) && ring.colors.length === 3 &&
    ring.colors.every((c) => Array.isArray(c) && c.length === 3 && c.every((v) => typeof v === "number"));
}

/** The ring as a thin border around a tab's picture: a gradient behind padding of one or two pixels. */
export function tabRingStyle(ring: Ring | null): { background: string; padding: number } | undefined {
  if (ring === null) return undefined;
  const background = ringBackground(ring);
  if (background === null) return undefined;
  return { background, padding: Math.min(2, Math.max(1, Math.round(ring.width / 2))) };
}

/** CSS background of the ring: a solid colour, or colours blended along the chosen angle; null when there is no ring. */
export function ringBackground(ring: Ring): string | null {
  if (!ring.enabled || ring.width <= 0) return null;
  const colors = ring.colors.slice(0, Math.min(Math.max(ring.count, 1), 3))
    .map(([r, g, b]) => `rgb(${r} ${g} ${b})`);
  return colors.length === 1 ? colors[0] : `linear-gradient(${ring.angle}deg, ${colors.join(", ")})`;
}
