import { useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { X } from "lucide-react";
import { useT } from "@/i18n";
import { APP_ICON, ChatAvatar } from "@/ui/chat-avatar";
import { accountHue, chatTitle, ringBackground, useInbox, type InboxEntry } from "@/ui/inbox";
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

/** A press that moves drags the window; a press that stays is a click. */
function usePressOrDrag(onClick: () => void) {
  const press = useRef<{ x: number; y: number; dragging: boolean } | null>(null);
  return {
    onPointerDown(event: React.PointerEvent<HTMLElement>) {
      if (event.button !== 0) return;
      event.currentTarget.setPointerCapture(event.pointerId);
      press.current = { x: event.clientX, y: event.clientY, dragging: false };
    },
    onPointerMove(event: React.PointerEvent<HTMLElement>) {
      const start = press.current;
      if (!start || start.dragging) return;
      if (Math.hypot(event.clientX - start.x, event.clientY - start.y) > DRAG_DISTANCE) {
        start.dragging = true;
        event.currentTarget.releasePointerCapture(event.pointerId);
        void getCurrentWindow().startDragging().catch(() => {});
      }
    },
    onPointerUp() {
      const start = press.current;
      press.current = null;
      if (start && !start.dragging) onClick();
    },
    onPointerCancel() { press.current = null; },
  };
}

const CLOSE_BUTTON =
  "absolute -left-1 -top-1 hidden size-5 items-center justify-center rounded-full bg-background text-muted-foreground shadow ring-1 ring-border hover:text-foreground group-hover:flex";

/** One bubble: the chat's avatar, and a close button that shows on hover. */
function Head({ entry, multiAccount, size, ring }: { entry: InboxEntry; multiAccount: boolean; size: number; ring: Ring }) {
  const t = useT();
  const title = chatTitle(entry, t);
  const handlers = usePressOrDrag(() => {
    void invoke("open_thread", { account: entry.account, thread: entry.thread }).catch(() => {});
  });
  const hint = entry.snippet ? `${title}: ${entry.snippet}` : title;
  return (
    <div className="group relative" style={{ width: size, height: size }}>
      <button type="button" aria-label={t("inbox.openChat", { name: title })} title={hint}
        className="cursor-pointer rounded-full" {...handlers}>
        <Circle size={size} ring={ring}>
          {(inner) => <ChatAvatar title={title} picture={entry.picture} group={entry.group} className="text-base" size={inner} />}
        </Circle>
      </button>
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
function Launcher({ size, ring, last }: { size: number; ring: Ring; last: InboxEntry | null }) {
  const t = useT();
  const handlers = usePressOrDrag(() => {
    const request = last
      ? invoke("open_thread", { account: last.account, thread: last.thread })
      : invoke("flyout_action", { action: "open" });
    void request.catch(() => {});
  });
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
      <button type="button" aria-label={t("inbox.leave")} title={t("inbox.leave")} className={CLOSE_BUTTON}
        onClick={() => void invoke("flyout_action", { action: "leave" }).catch(() => {})}>
        <X className="size-3" />
      </button>
    </div>
  );
}

/** The floating chat heads: one bubble per unread chat, in a window that has no background. */
export function Heads() {
  const t = useT();
  const { entries, more, size, launcher, last, ring } = useInbox();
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
  return (
    <main className="flex h-screen flex-col items-center gap-2.5 overflow-hidden py-2.5 select-none">
      {launcher && <Launcher size={size} ring={ring} last={last} />}
      {entries.map((entry) => (
        <Head key={`${entry.account}/${entry.thread}`} entry={entry} multiAccount={multiAccount} size={size} ring={ring} />
      ))}
      {more > 0 && (
        <button type="button" aria-label={t("inbox.more", { count: more })} title={t("inbox.more", { count: more })}
          style={{ width: size, height: size }}
          className="flex items-center justify-center rounded-full bg-secondary text-sm font-semibold text-secondary-foreground shadow-md"
          onClick={() => void invoke("flyout_action", { action: "open" }).catch(() => {})}>
          +{more}
        </button>
      )}
    </main>
  );
}
