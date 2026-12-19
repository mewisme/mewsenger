import { useEffect, useRef, useState } from "react";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { useT } from "@/i18n";
import { ringBackground } from "@/ui/inbox";
import type { Ring } from "@/ui/preferences";

/** Waits this long after the last change before saving, so dragging a slider saves once. */
const SAVE_DELAY_MS = 400;

const toHex = (color: [number, number, number]) =>
  `#${color.map((part) => part.toString(16).padStart(2, "0")).join("")}`;

function fromHex(hex: string): [number, number, number] {
  const value = Number.parseInt(hex.slice(1), 16);
  return [(value >> 16) & 255, (value >> 8) & 255, value & 255];
}

/** Settings for the ring around each chat head: colours (one to three), the direction they blend in, and its width. */
export function HeadsRing({ ring, disabled, onSave }: {
  ring: Ring;
  disabled: boolean;
  onSave: (ring: Ring) => void;
}) {
  const t = useT();
  const [draft, setDraft] = useState(ring);
  const saved = useRef(ring);
  // What the backend stored wins, e.g. after a failed save.
  useEffect(() => {
    saved.current = ring;
    setDraft(ring);
  }, [ring]);
  useEffect(() => {
    if (JSON.stringify(draft) === JSON.stringify(saved.current)) return;
    const timer = window.setTimeout(() => {
      saved.current = draft;
      onSave(draft);
    }, SAVE_DELAY_MS);
    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [draft]);

  const change = (patch: Partial<Ring>) => setDraft((current) => ({ ...current, ...patch }));
  const setColor = (index: number, hex: string) =>
    change({ colors: draft.colors.map((color, i) => (i === index ? fromHex(hex) : color)) as Ring["colors"] });

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center justify-between gap-4">
        <div className="flex min-w-0 flex-col gap-0.5">
          <Label htmlFor="pref-ring" className="text-sm font-medium">{t("ring.title")}</Label>
          <p className="text-xs text-muted-foreground">{t("ring.hint")}</p>
        </div>
        <Switch id="pref-ring" aria-label={t("ring.title")} checked={draft.enabled} disabled={disabled}
          onCheckedChange={(enabled) => change({ enabled })} />
      </div>
      {draft.enabled && (
        <div className="flex flex-wrap items-center gap-x-5 gap-y-3 pl-1">
          <span aria-hidden="true" className="size-12 shrink-0 rounded-full bg-muted"
            style={{ background: ringBackground(draft) ?? undefined, padding: Math.max(draft.width, 1) }}>
            <span className="block size-full rounded-full bg-background" />
          </span>
          <div className="flex items-center gap-2">
            {draft.colors.slice(0, draft.count).map((color, index) => (
              <input key={index} type="color" value={toHex(color)} disabled={disabled}
                aria-label={t("ring.color", { n: index + 1 })}
                className="size-8 cursor-pointer rounded border border-border bg-transparent p-0.5"
                onChange={(event) => setColor(index, event.target.value)} />
            ))}
            <Select value={String(draft.count)} disabled={disabled}
              onValueChange={(value) => change({ count: Number(value) })}>
              <SelectTrigger aria-label={t("ring.colors")} className="w-28"><SelectValue /></SelectTrigger>
              <SelectContent>
                {[1, 2, 3].map((n) => (
                  <SelectItem key={n} value={String(n)}>{t("ring.colorCount", { n })}</SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <label className="flex items-center gap-2 text-xs text-muted-foreground">
            {t("ring.width")}
            <input type="range" min={1} max={8} step={1} value={draft.width} disabled={disabled}
              aria-label={t("ring.width")}
              onChange={(event) => change({ width: Number(event.target.value) })} />
            <span className="w-7 tabular-nums">{draft.width}px</span>
          </label>
          {draft.count > 1 && (
            <label className="flex items-center gap-2 text-xs text-muted-foreground">
              {t("ring.angle")}
              <input type="range" min={0} max={359} step={5} value={draft.angle} disabled={disabled}
                aria-label={t("ring.angle")}
                onChange={(event) => change({ angle: Number(event.target.value) })} />
              <span className="w-9 tabular-nums">{draft.angle}°</span>
            </label>
          )}
        </div>
      )}
    </div>
  );
}
