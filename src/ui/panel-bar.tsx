import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { invoke } from "@/lib/ipc";
import { listen } from "@tauri-apps/api/event";
import { Maximize2, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { useT } from "@/i18n";
import type { PanelView } from "@/ui/local-view";

/** The strip above the chat in the panel: the chat's name, and buttons to widen or close it. */
export function PanelBar({ initial }: { initial: PanelView }) {
  const t = useT();
  const [title, setTitle] = useState(initial.title);

  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    let detach: (() => void) | undefined;
    void listen<PanelView>("panel-changed", (event) => {
      if (active && typeof event.payload?.title === "string") setTitle(event.payload.title);
    }).then((unlisten) => {
      if (active) detach = unlisten;
      else unlisten();
    }).catch(() => { /* The title from the address stays. */ });
    return () => {
      active = false;
      detach?.();
    };
  }, []);

  const act = (action: "expand" | "close") => void invoke("panel_action", { action }).catch(() => {});
  return (
    <header className="flex h-8 items-center gap-1 bg-background pl-3 pr-1 select-none">
      <span className="min-w-0 flex-1 truncate text-xs font-medium">{title.trim() || t("inbox.untitled")}</span>
      <Button type="button" variant="ghost" size="icon-xs" aria-label={t("panel.expand")} title={t("panel.expand")}
        onClick={() => act("expand")}>
        <Maximize2 />
      </Button>
      <Button type="button" variant="ghost" size="icon-xs" aria-label={t("panel.close")} title={t("panel.close")}
        onClick={() => act("close")}>
        <X />
      </Button>
    </header>
  );
}
