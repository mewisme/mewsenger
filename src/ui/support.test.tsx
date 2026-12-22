// @vitest-environment jsdom
import { afterAll, afterEach, beforeAll, beforeEach, expect, test, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Settings } from "./settings";
import type { SupportState } from "./support";

const mock = vi.hoisted(() => ({
  invoke: vi.fn(),
  changed: undefined as ((event: { payload: unknown }) => void) | undefined,
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mock.invoke, isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: (event: { payload: unknown }) => void) => {
    if (name === "support-changed") mock.changed = handler;
    return Promise.resolve(() => {});
  },
}));
vi.mock("@tauri-apps/plugin-autostart", () => ({
  isEnabled: () => Promise.resolve(false),
  enable: () => Promise.resolve(),
  disable: () => Promise.resolve(),
}));

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class {
    observe() {}
    unobserve() {}
    disconnect() {}
  });
});
afterAll(() => vi.unstubAllGlobals());
afterEach(cleanup);

const base: SupportState = {
  telemetry_available: true, telemetry: null, ask_consent: false, upload_available: false, unclean_exit: false,
};

function backend(state: Partial<SupportState>) {
  let current = { ...base, ...state };
  mock.invoke.mockImplementation((command: string, args?: { allowed: boolean }) => {
    if (command === "get_preferences") return Promise.resolve({});
    if (command === "get_support_state") return Promise.resolve(current);
    if (command === "set_telemetry_consent") {
      current = { ...current, telemetry: args!.allowed, ask_consent: false };
      return Promise.resolve(current);
    }
    if (command === "create_report") {
      return Promise.resolve({ bytes: 2048, files: [{ path: "app.log", bytes: 2048, truncated: true, text: "boom" }] });
    }
    if (command === "save_report") return Promise.resolve(true);
    if (command === "send_report") return Promise.resolve({ report_id: "R-42" });
    return Promise.reject(new Error(`unexpected ${command}`));
  });
}

beforeEach(() => {
  mock.invoke.mockReset();
  mock.changed = undefined;
});

test.each([["Allow", true], ["No thanks", false]])("answering %s saves the consent", async (button, allowed) => {
  backend({ ask_consent: true });
  const user = userEvent.setup();
  render(<Settings version="1.0.0" />);
  await user.click(await screen.findByRole("button", { name: button }));
  expect(mock.invoke).toHaveBeenCalledWith("set_telemetry_consent", { allowed });
  await waitFor(() => expect(screen.queryByRole("button", { name: button })).toBeNull());
  await user.click(screen.getByRole("tab", { name: "Privacy" }));
  const toggle = screen.getByRole("switch", { name: "Send anonymous usage and error data" });
  expect(toggle.getAttribute("aria-checked")).toBe(String(allowed));
});

test("the telemetry switch is hidden until telemetry is available", async () => {
  backend({ telemetry_available: false });
  const user = userEvent.setup();
  render(<Settings version="1.0.0" />);
  await user.click(screen.getByRole("tab", { name: "Privacy" }));
  const name = "Send anonymous usage and error data";
  expect(screen.queryByRole("switch", { name })).toBeNull();
  act(() => mock.changed!({ payload: { ...base, telemetry: true } }));
  expect(screen.getByRole("switch", { name }).getAttribute("aria-checked")).toBe("true");
});

test("the crash notice opens a report that can only be saved without upload", async () => {
  backend({ unclean_exit: true });
  const user = userEvent.setup();
  render(<Settings version="1.0.0" />);
  expect(await screen.findByText("Mewsenger closed unexpectedly last time")).toBeTruthy();
  await user.click(screen.getByRole("button", { name: "Create report" }));
  expect(await screen.findByText("boom")).toBeTruthy();
  expect(screen.getByText("Total size: 2.0 KB")).toBeTruthy();
  expect(screen.getByText(/truncated/)).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Send" })).toBeNull();
  await user.type(screen.getByRole("textbox", { name: "What happened? (optional)" }), "it froze");
  await user.click(screen.getByRole("button", { name: "Save to file" }));
  expect(mock.invoke).toHaveBeenCalledWith("save_report", { description: "it froze" });
  expect(await screen.findByText("Report saved.")).toBeTruthy();
});

test("sending from About passes the description and shows the report id", async () => {
  backend({ upload_available: true });
  const user = userEvent.setup();
  render(<Settings version="1.0.0" />);
  await user.click(screen.getByRole("tab", { name: "About" }));
  await user.click(screen.getByRole("button", { name: /Create report|Report a problem/ }));
  await screen.findByText("boom");
  await user.type(screen.getByRole("textbox", { name: "What happened? (optional)" }), "no toast");
  await user.click(screen.getByRole("button", { name: "Send" }));
  expect(mock.invoke).toHaveBeenCalledWith("send_report", { description: "no toast" });
  expect(await screen.findByText("Report sent. ID: R-42")).toBeTruthy();
  expect(screen.getByText("Reports are kept for about 90 days.")).toBeTruthy();
});
