import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Settings as SettingsIcon } from "lucide-react";
import { ScrollArea } from "@/components/ui/scroll-area";
import { useT } from "@/i18n";
import { ChatAvatar } from "@/ui/chat-avatar";
import { accountHue, chatTitle, timeAgo, useInbox, type InboxEntry } from "@/ui/inbox";

/** The tray flyout: the unread chats of every account, newest first. */
export function Flyout() {
  const t = useT();
  const { entries, mode } = useInbox();
  const title = mode === "recent" ? t("inbox.recent") : t("inbox.title", { count: entries.length });
  const [now, setNow] = useState(() => Date.now());
  // Message ages move on while the flyout stays open.
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(timer);
  }, []);
  // Escape closes it like a menu.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") void invoke("flyout_action", { action: "close" }).catch(() => {});
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  const multiAccount = new Set(entries.map((entry) => entry.account)).size > 1;
  const open = (entry: InboxEntry) => {
    void invoke("open_thread", { account: entry.account, thread: entry.thread }).catch(() => {});
  };
  return (
    <main className="flex h-screen flex-col overflow-hidden rounded-lg border bg-background text-foreground">
      <header className="flex h-11 shrink-0 items-center justify-between px-3">
        <h1 className="text-sm font-semibold">{title}</h1>
        <button type="button" className="rounded p-1.5 text-muted-foreground hover:bg-accent hover:text-accent-foreground"
          aria-label={t("inbox.settings")} title={t("inbox.settings")}
          onClick={() => void invoke("flyout_action", { action: "settings" }).catch(() => {})}>
          <SettingsIcon className="size-4" />
        </button>
      </header>
      <ScrollArea className="min-h-0 flex-1 border-t">
        {entries.length === 0 ? (
          <p className="px-3 py-10 text-center text-sm text-muted-foreground">{mode === "recent" ? t("inbox.emptyRecent") : t("inbox.empty")}</p>
        ) : (
          <ul aria-label={title}>
            {entries.map((entry) => {
              const name = chatTitle(entry, t);
              return (
                <li key={`${entry.account}/${entry.thread}`}>
                  <button type="button" onClick={() => open(entry)}
                    aria-label={t("inbox.openChat", { name })}
                    className="flex w-full items-center gap-3 px-3 py-2 text-left hover:bg-accent">
                    <span className="relative shrink-0">
                      <ChatAvatar title={name} picture={entry.picture} group={entry.group} />
                      {multiAccount && (
                        <span aria-hidden="true" title={entry.account_name}
                          className="absolute -bottom-0.5 -right-0.5 size-3 rounded-full border-2 border-background"
                          style={{ backgroundColor: `hsl(${accountHue(entry.account)} 65% 50%)` }} />
                      )}
                    </span>
                    <span className="flex min-w-0 flex-1 flex-col">
                      <span className="flex items-baseline justify-between gap-2">
                        <span className={`truncate text-sm ${entry.unread ? "font-semibold" : "font-normal"}`}>{name}</span>
                        <span className="shrink-0 text-xs text-muted-foreground">{timeAgo(entry.at, now, t)}</span>
                      </span>
                      {entry.snippet && <span className="truncate text-xs text-muted-foreground">{entry.snippet}</span>}
                    </span>
                    {entry.unread && <span aria-hidden="true" className="size-2 shrink-0 rounded-full bg-primary" />}
                  </button>
                </li>
              );
            })}
          </ul>
        )}
      </ScrollArea>
      <footer className="flex h-10 shrink-0 items-center border-t px-3">
        <button type="button" className="text-xs text-muted-foreground hover:text-foreground"
          onClick={() => void invoke("flyout_action", { action: "open" }).catch(() => {})}>
          {t("inbox.open")}
        </button>
      </footer>
    </main>
  );
}
