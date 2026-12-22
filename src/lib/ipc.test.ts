// @vitest-environment jsdom
import { beforeEach, expect, test, vi } from "vitest";

const calls = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => calls(...args), isTauri: () => true }));

import { invoke, logUncaughtErrors } from "./ipc";

// Braces: a hook that returns a function has it run as cleanup.
beforeEach(() => { calls.mockReset(); });

test("a refused command is logged and still refused", async () => {
  calls.mockImplementation((command: string) => command === "add_account" ? Promise.reject("local view required") : Promise.resolve());
  await expect(invoke("add_account", { name: "x" })).rejects.toBe("local view required");
  expect(calls).toHaveBeenLastCalledWith("log_view_error", { what: "add_account", detail: "local view required" });
});

test("a command that works is passed through and nothing else is called", async () => {
  calls.mockResolvedValue(7);
  await expect(invoke("check_update")).resolves.toBe(7);
  expect(calls.mock.calls).toEqual([["check_update"]]);
});

test("what a refusal quotes stays out of the log", async () => {
  calls.mockImplementation((command: string) => command === "add_account"
    ? Promise.reject('invalid args `name` for command `add_account`: invalid type: string "Nguyen An"')
    : Promise.resolve());
  await expect(invoke("add_account")).rejects.toContain("Nguyen An");
  expect(JSON.stringify(calls.mock.lastCall)).not.toContain("Nguyen An");
});

test("a script error is logged without its message", () => {
  calls.mockResolvedValue(undefined);
  logUncaughtErrors(window);
  const error = new TypeError("cannot read Nguyen An");
  window.dispatchEvent(new ErrorEvent("error", { error, message: error.message, filename: "http://tauri.localhost/assets/app.js?v=1", lineno: 7 }));
  expect(calls.mock.calls).toEqual([["log_view_error", { what: "script", detail: "TypeError app.js:7" }]]);
});

test("a log that cannot be written does not replace the command's own error", async () => {
  calls.mockImplementation((command: string) => Promise.reject(command));
  await expect(invoke("send_report")).rejects.toBe("send_report");
});
