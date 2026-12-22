import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { X } from "lucide-react";
import { useT } from "@/i18n";
import { cn } from "@/lib/utils";
import { APP_ICON, ChatAvatar } from "@/ui/chat-avatar";
import {
  accountHue, badgeLabel, chatTitle, clipPreview, ringBackground, useInbox,
  type BadgeColors, type HeadsBubble, type InboxEntry, type Peek,
} from "@/ui/inbox";
import type { Ring } from "@/ui/preferences";

/** Pointer travel that turns a press into a drag of the whole stack. */
const DRAG_DISTANCE = 4;

/** The circle a bubble is drawn in: the ring when there is one, the avatar inside it. */
function Circle({ size, ring, children }: { size: number; ring: Ring; children: (inner: number) => React.ReactNode }) {
  const background = ringBackground(ring);
  const padding = background ? ring.width : 0;
  return (
    <span className="flex items-center justify-center rounded-full shadow-md"
      style={{ width: size, height: size, padding, background: background ?? undefined }}>
      {children(size - 2 * padding)}
    </span>
  );
}

/** The count on a head, in the Windows accent colour, at its top right. */
function CountBadge({ count, colors, size }: { count: number; colors: BadgeColors; size: number }) {
  const d = Math.max(16, Math.round(size * 0.32));
  const rgb = ([r, g, b]: BadgeColors["background"]) => `rgb(${r} ${g} ${b})`;
  return (
    <span aria-hidden="true" data-testid="count-badge"
      className="pointer-events-none absolute -right-0.5 -top-0.5 flex items-center justify-center rounded-full font-semibold leading-none tabular-nums"
      style={{
        minWidth: d, height: d, padding: "0 4px", fontSize: Math.round(d * 0.6),
        background: rgb(colors.background), color: rgb(colors.text),
      }}>
      {badgeLabel(count)}
    </span>
  );
}

/** A press that moves drags the window; a press that stays is a click. */
function usePressOrDrag(onClick: () => void, beforeDrag?: () => Promise<unknown>) {
  const press = useRef<{ x: number; y: number; dragging: boolean } | null>(null);
  const lastPointer = useRef(0);
  return {
    onPointerDown(event: React.PointerEvent<HTMLElement>) {
      if (event.button !== 0) return;
      lastPointer.current = Date.now();
      event.currentTarget.setPointerCapture(event.pointerId);
      press.current = { x: event.clientX, y: event.clientY, dragging: false };
    },
    onPointerMove(event: React.PointerEvent<HTMLElement>) {
      const start = press.current;
      if (!start || start.dragging) return;
      if (Math.hypot(event.clientX - start.x, event.clientY - start.y) > DRAG_DISTANCE) {
        start.dragging = true;
        event.currentTarget.releasePointerCapture(event.pointerId);
        // The bubble goes first: the window is wider while it shows, and a drag moves the window.
        void (async () => {
          await beforeDrag?.().catch(() => {});
          await getCurrentWindow().startDragging();
        })().catch(() => {});
      }
    },
    onPointerUp() {
      const start = press.current;
      press.current = null;
      lastPointer.current = Date.now();
      if (start && !start.dragging) onClick();
    },
    onPointerCancel() { press.current = null; },
    // Enter and Space on the focused button. Some pointers (touch, pen, remote input) also send a
    // click with no detail after the press that already acted: that one is not a key.
    onClick(event: React.MouseEvent<HTMLElement>) {
      if (event.detail === 0 && Date.now() - lastPointer.current > KEY_AFTER_POINTER_MS) onClick();
    },
  };
}

const KEY_AFTER_POINTER_MS = 1000;

const CLOSE_BUTTON =
  "absolute -left-1 -top-1 hidden size-5 items-center justify-center rounded-full bg-background text-muted-foreground shadow ring-1 ring-border hover:text-foreground focus-visible:flex group-hover:flex group-has-[:focus-visible]:flex";

/** One bubble: the chat's avatar, and a close button that shows on hover. */
function Head({ entry, multiAccount, size, ring, badge, counted, peeking, open, beforeDrag }: {
  entry: InboxEntry; multiAccount: boolean; size: number; ring: Ring; badge: BadgeColors; counted: boolean;
  /** A new message from this chat is on show: a group wears the sender's picture. */
  peeking: boolean;
  /** Its chat is open in the panel. */
  open: boolean;
  beforeDrag?: () => Promise<unknown>;
}) {
  const t = useT();
  const title = chatTitle(entry, t);
  const handlers = usePressOrDrag(() => {
    void invoke("open_panel", { account: entry.account, thread: entry.thread }).catch(() => {});
  }, beforeDrag);
  const sender = peeking && entry.group ? entry.sender : null;
  const hint = entry.snippet ? `${title}: ${entry.snippet}` : title;
  const count = counted && entry.unread_count !== null && entry.unread_count > 0 ? entry.unread_count : null;
  const label = t("inbox.openChat", { name: title });
  return (
    <div className="group relative" style={{ width: size, height: size }}>
      <button type="button" aria-label={count === null ? label : `${label}, ${t("inbox.unread", { count })}`} title={hint} aria-pressed={open}
        className={cn("cursor-pointer rounded-full", open && "outline-2 outline-offset-2 outline-primary")} {...handlers}>
        <Circle size={size} ring={ring}>
          {(inner) => sender
            ? <ChatAvatar title={sender.name} picture={sender.picture} group={false} className="text-base" size={inner} />
            : <ChatAvatar title={title} picture={entry.picture} group={entry.group} className="text-base" size={inner} />}
        </Circle>
      </button>
      {count !== null && <CountBadge count={count} colors={badge} size={size} />}
      {multiAccount && (
        <span aria-hidden="true" title={entry.account_name}
          className="pointer-events-none absolute bottom-0 left-0 size-3.5 rounded-full border-2 border-background"
          style={{ backgroundColor: `hsl(${accountHue(entry.account)} 65% 50%)` }} />
      )}
      <button type="button" aria-label={t("inbox.dismiss", { name: title })} title={t("inbox.dismiss", { name: title })}
        className={CLOSE_BUTTON}
        onClick={() => void invoke("dismiss_head", { account: entry.account, thread: entry.thread }).catch(() => {})}>
        <X className="size-3" />
      </button>
    </div>
  );
}

/**
 * The bubble that brings the window back, drawn as the chat last open in the
 * account last shown (or the app icon when there is none); it opens that chat.
 * Its close button ends the chat heads.
 */
function Launcher({ size, ring, last, total, badge, beforeDrag }: {
  size: number; ring: Ring; last: InboxEntry | null; total: number; badge: BadgeColors;
  beforeDrag?: () => Promise<unknown>;
}) {
  const t = useT();
  const handlers = usePressOrDrag(() => {
    const request = last
      ? invoke("open_panel", { account: last.account, thread: last.thread })
      : invoke("heads_action", { action: "open" });
    void request.catch(() => {});
  }, beforeDrag);
  const name = last ? chatTitle(last, t) : t("inbox.restore");
  return (
    <div className="group relative" style={{ width: size, height: size }}>
      <button type="button" aria-label={t("inbox.restore")} title={last ? `${t("inbox.restore")}: ${name}` : name}
        className="cursor-pointer rounded-full" {...handlers}>
        <Circle size={size} ring={ring}>
          {(inner) => last
            ? <ChatAvatar title={name} picture={last.picture} group={last.group} className="text-base" size={inner} />
            : <img src={APP_ICON} alt="" className="rounded-full bg-secondary object-cover"
                style={{ width: inner, height: inner }} />}
        </Circle>
      </button>
      {total > 0 && <CountBadge count={total} colors={badge} size={size} />}
      <button type="button" aria-label={t("inbox.leave")} title={t("inbox.leave")} className={CLOSE_BUTTON}
        onClick={() => void invoke("heads_action", { action: "leave" }).catch(() => {})}>
        <X className="size-3" />
      </button>
    </div>
  );
}

const BUBBLE_SHOW_MS = 5000;
const BUBBLE_REHIDE_MS = 3000;
const BUBBLE_LEAVE_MS = 200;

/**
 * The message that just came, beside its head. It slides in from the side of the head
 * (only fades when motion is reduced), stays a few seconds or until opened, and fades out.
 */
function PeekBubble({ entry, peek, size, mode, onDone, onOpen }: {
  entry: InboxEntry; peek: Peek; size: number; mode: HeadsBubble; onDone: () => void; onOpen: () => void;
}) {
  const ref = useRef<HTMLButtonElement>(null);
  const [phase, setPhase] = useState<"enter" | "shown" | "leave">("enter");
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const done = useRef(onDone);
  done.current = onDone;
  const reduced = document.documentElement.dataset.motion === "reduce";

  useEffect(() => {
    ref.current?.getBoundingClientRect(); // the first style is applied before it changes
    setPhase("shown");
  }, []);
  const leave = () => {
    setPhase("leave");
    timer.current = setTimeout(() => done.current(), BUBBLE_LEAVE_MS);
  };
  const hideIn = (ms: number) => {
    clearTimeout(timer.current);
    if (mode === "auto") timer.current = setTimeout(leave, ms);
  };
  useEffect(() => {
    hideIn(BUBBLE_SHOW_MS);
    return () => clearTimeout(timer.current);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const away = peek.side === "right" ? 8 : -8;
  const hidden = phase !== "shown";
  const style: React.CSSProperties = {
    top: peek.top,
    maxWidth: peek.width,
    width: "max-content",
    [peek.side === "right" ? "right" : "left"]: size + 12 + 8,
    opacity: hidden ? 0 : 1,
    transform: hidden && !reduced ? `translateX(${away}px)` : "translateX(0)",
    transition: reduced
      ? "opacity var(--motion-fade) linear"
      : phase === "leave"
        ? "opacity var(--motion-fast) var(--ease-out)"
        : "opacity var(--motion-base) var(--ease-out), transform var(--motion-base) var(--ease-out)",
    willChange: "transform, opacity",
  };
  return (
    <button ref={ref} type="button" title={entry.snippet} style={style}
      className="absolute line-clamp-5 cursor-pointer rounded-2xl bg-popover px-3 py-2.5 text-left text-[13px] leading-[18px] text-popover-foreground shadow-lg ring-1 ring-border select-none [overflow-wrap:anywhere]"
      onPointerEnter={() => { if (mode === "auto" && phase === "shown") clearTimeout(timer.current); }}
      onPointerLeave={() => { if (phase === "shown") hideIn(BUBBLE_REHIDE_MS); }}
      onClick={onOpen}>
      {clipPreview(entry.snippet)}
    </button>
  );
}

/** The floating chat heads: one bubble per unread chat, in a window that has no background. */
export function Heads() {
  const t = useT();
  const { entries, more, size, launcher, last, ring, badge, bubble, peek, panel } = useInbox();
  const peeked = peek ? entries.find((e) => e.account === peek.account && e.thread === peek.thread) ?? null : null;
  const endPeek = () => {
    if (peek) void invoke("end_peek", { account: peek.account, thread: peek.thread }).catch(() => {});
  };
  const beforeDrag = peek ? () => invoke("end_peek", { account: peek.account, thread: peek.thread }) : undefined;
  // Without a bubble, the sender's picture is shown for a moment and then the head is itself again.
  const peekKey = peek ? `${peek.account}/${peek.thread}` : "";
  const bare = peek !== null && peek.width === 0;
  useEffect(() => {
    if (!bare) return;
    const id = setTimeout(endPeek, BUBBLE_SHOW_MS);
    return () => clearTimeout(id);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [bare, peek?.account, peek?.thread]);
  useEffect(() => {
    const { body, documentElement } = document;
    const previous = [body.style.background, documentElement.style.background];
    body.style.background = "transparent";
    documentElement.style.background = "transparent";
    return () => {
      body.style.background = previous[0];
      documentElement.style.background = previous[1];
    };
  }, []);
  const multiAccount = new Set(entries.map((entry) => entry.account)).size > 1;
  // A count on every head, or, when a page cannot count, one total on the launcher.
  const counted = entries.every((entry) => entry.unread_count !== null);
  return (
    <main className="relative h-screen w-screen overflow-hidden select-none">
      <div className="absolute top-0 flex flex-col items-center gap-2.5 py-2.5"
        style={{ width: size + 12, [peek?.side === "right" && peek.width > 0 ? "right" : "left"]: 0 }}>
      {launcher && <Launcher size={size} ring={ring} last={last} badge={badge} beforeDrag={beforeDrag}
        total={counted ? 0 : entries.length + more} />}
      {entries.map((entry) => (
        <Head key={`${entry.account}/${entry.thread}`} entry={entry} multiAccount={multiAccount} size={size}
          ring={ring} badge={badge} counted={counted} beforeDrag={beforeDrag}
          peeking={peek?.account === entry.account && peek.thread === entry.thread}
          open={panel?.[0] === entry.account && panel[1] === entry.thread} />
      ))}
      {more > 0 && (
        <button type="button" aria-label={t("inbox.more", { count: more })} title={t("inbox.more", { count: more })}
          style={{ width: size, height: size }}
          className="flex items-center justify-center rounded-full bg-secondary text-sm font-semibold text-secondary-foreground shadow-md"
          onClick={() => void invoke("heads_action", { action: "open" }).catch(() => {})}>
          +{more}
        </button>
      )}
      </div>
      {peek && peek.width > 0 && peeked && bubble !== "off" && (
        <PeekBubble key={peekKey} entry={peeked} peek={peek} size={size} mode={bubble} onDone={endPeek}
          onOpen={() => void invoke("open_panel", { account: peeked.account, thread: peeked.thread }).catch(() => {})} />
      )}
    </main>
  );
}
