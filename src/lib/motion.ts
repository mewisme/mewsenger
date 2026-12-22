import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { invoke } from "@/lib/ipc";
import { listen } from "@tauri-apps/api/event";

export type Motion = "reduce" | "full";

/** The animation choice in effect; `follows_system` when none was saved. */
export interface MotionState {
  motion: Motion;
  follows_system: boolean;
}

function isMotionState(value: unknown): value is MotionState {
  if (typeof value !== "object" || value === null) return false;
  const state = value as Record<string, unknown>;
  return (state.motion === "reduce" || state.motion === "full") && typeof state.follows_system === "boolean";
}

/**
 * Keeps `data-motion` on <html> equal to the motion the app is in (the stylesheet reads it
 * instead of the system media query, so a choice in Settings wins either way).
 */
export function useMotion(): MotionState | null {
  const [state, setState] = useState<MotionState | null>(null);

  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    let detach: (() => void) | undefined;
    const apply = (next: unknown) => {
      if (!active || !isMotionState(next)) return;
      document.documentElement.dataset.motion = next.motion;
      setState(next);
    };
    void listen("motion-changed", (event) => apply(event.payload))
      .then((unlisten) => {
        if (active) detach = unlisten;
        else unlisten();
      })
      .catch(() => { /* The first read below still works. */ });
    void invoke("get_motion").then(apply).catch(() => { /* Stays on the default. */ });
    return () => {
      active = false;
      detach?.();
    };
  }, []);

  return state;
}
