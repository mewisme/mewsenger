import { useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { X } from "lucide-react";
import { useT } from "@/i18n";
import { ChatAvatar } from "@/ui/chat-avatar";
import { accountHue, chatTitle, useInbox, type InboxEntry } from "@/ui/inbox";

/** Pointer travel that turns a press into a drag of the whole stack. */
const DRAG_DISTANCE = 4;

/** One bubble. A press that moves drags the window; a press that stays is a click. */
function Head({ entry, multiAccount, size }: { entry: InboxEntry; multiAccount: boolean; size: number }) {
  const t = useT();
  const title = chatTitle(entry, t);
  const press = useRef<{ x: number; y: number; dragging: boolean } | null>(null);
  const hint = entry.snippet ? `${title}: ${entry.snippet}` : title;
  return (
    <div className="group relative" style={{ width: size, height: size }}>
      <button type="button" aria-label={t("inbox.openChat", { name: title })} title={hint}
        style={{ width: size, height: size }}
        className="cursor-pointer rounded-full shadow-lg ring-2 ring-background"
        onPointerDown={(event) => {
          if (event.button !== 0) return;
          event.currentTarget.setPointerCapture(event.pointerId);
          press.current = { x: event.clientX, y: event.clientY, dragging: false };
        }}
        onPointerMove={(event) => {
          const start = press.current;
          if (!start || start.dragging) return;
          if (Math.hypot(event.clientX - start.x, event.clientY - start.y) > DRAG_DISTANCE) {
            start.dragging = true;
            event.currentTarget.releasePointerCapture(event.pointerId);
            void getCurrentWindow().startDragging().catch(() => {});
          }
        }}
        onPointerUp={() => {
          const start = press.current;
          press.current = null;
          if (start && !start.dragging) {
            void invoke("open_thread", { account: entry.account, thread: entry.thread }).catch(() => {});
          }
        }}
        onPointerCancel={() => { press.current = null; }}>
        <ChatAvatar title={title} picture={entry.picture} className="text-base" size={size} />
      </button>
      {multiAccount && (
        <span aria-hidden="true" title={entry.account_name}
          className="pointer-events-none absolute bottom-0 left-0 size-3.5 rounded-full border-2 border-background"
          style={{ backgroundColor: `hsl(${accountHue(entry.account)} 65% 50%)` }} />
      )}
      <button type="button" aria-label={t("inbox.dismiss", { name: title })} title={t("inbox.dismiss", { name: title })}
        className="absolute -left-1 -top-1 hidden size-5 items-center justify-center rounded-full bg-background text-muted-foreground shadow ring-1 ring-border hover:text-foreground group-hover:flex"
        onClick={() => void invoke("dismiss_head", { account: entry.account, thread: entry.thread }).catch(() => {})}>
        <X className="size-3" />
      </button>
    </div>
  );
}

/** The floating chat heads: one bubble per unread chat, in a window that has no background. */
export function Heads() {
  const t = useT();
  const { entries, more, size } = useInbox();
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
      {entries.map((entry) => (
        <Head key={`${entry.account}/${entry.thread}`} entry={entry} multiAccount={multiAccount} size={size} />
      ))}
      {more > 0 && (
        <button type="button" aria-label={t("inbox.more", { count: more })} title={t("inbox.more", { count: more })}
          style={{ width: size, height: size }}
          className="flex items-center justify-center rounded-full bg-secondary text-sm font-semibold text-secondary-foreground shadow-lg ring-2 ring-background"
          onClick={() => void invoke("flyout_action", { action: "open" }).catch(() => {})}>
          +{more}
        </button>
      )}
    </main>
  );
}
