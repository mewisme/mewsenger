import { invoke as rawInvoke, isTauri } from "@tauri-apps/api/core";

/** Puts a view's failure in the app's log. Never throws. */
function logViewError(what: string, detail: string): void {
  if (!isTauri?.()) return;
  void Promise.resolve(rawInvoke("log_view_error", { what, detail })).catch(() => {});
}

/** As Tauri's `invoke`; a refused command is also logged. Views call only this. */
export const invoke = ((...args: Parameters<typeof rawInvoke>) =>
  Promise.resolve(rawInvoke(...args)).catch((error: unknown) => {
    // Tauri's own refusals quote the argument they rejected after a colon.
    logViewError(args[0], String(error).split(":")[0]);
    throw error;
  })) as typeof rawInvoke;

/** Where a script failed. Never the message, which may quote a chat. */
function site(error: unknown, file?: string, line?: number): string {
  const name = error instanceof Error ? error.name : "Error";
  return file ? `${name} ${file.split("/").pop()?.split("?")[0]}:${line}` : name;
}

export function logUncaughtErrors(target: Window): void {
  target.addEventListener("error", (event) => logViewError("script", site(event.error, event.filename, event.lineno)));
  target.addEventListener("unhandledrejection", (event) => {
    // A refused command is a string and was logged by `invoke`.
    if (event.reason instanceof Error) logViewError("promise", site(event.reason));
  });
}

const onRenderError = (error: unknown) => {
  console.error(error);
  logViewError("render", site(error));
};

export const rootErrorOptions = { onCaughtError: onRenderError, onUncaughtError: onRenderError };
