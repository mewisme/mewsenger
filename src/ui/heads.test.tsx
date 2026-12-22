// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { Heads } from "./heads";
import type { InboxEntry, InboxView } from "./inbox";

const runtime = vi.hoisted(() => ({ invoke: vi.fn(), listen: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: runtime.invoke, isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: runtime.listen }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ startDragging: () => Promise.resolve() }) }));

function entry(thread: string, extra: Partial<InboxEntry> = {}): InboxEntry {
  return {
    account: "a1", account_name: "Home", thread, title: `Chat ${thread}`, snippet: "hello", picture: null,
    at: 1, group: false, unread: true, unread_count: 1, sender: null, ...extra,
  };
}

function view(entries: InboxEntry[], extra: Partial<InboxView> = {}): InboxView {
  return {
    entries, more: 0, size: 56, launcher: false, last: null,
    ring: { enabled: false, width: 3, angle: 135, count: 2, colors: [[1, 2, 3], [4, 5, 6], [7, 8, 9]] },
    badge: { background: [128, 0, 128], text: [255, 255, 255] },
    bubble: "auto", peek: null, panel: null,
    ...extra,
  };
}

function show(next: InboxView) {
  runtime.invoke.mockImplementation((command: string) =>
    command === "list_inbox" ? Promise.resolve(next) : Promise.resolve(undefined));
}

beforeEach(() => {
  runtime.invoke.mockReset();
  runtime.listen.mockReset().mockImplementation(() => Promise.resolve(() => {}));
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

test("each head carries its own unread count in the accent colours, capped at 9+", async () => {
  show(view([entry("1", { unread_count: 3 }), entry("2", { unread_count: 25 })]));
  render(<Heads />);
  await screen.findByRole("button", { name: "Open chat with Chat 1, 3 unread" });
  const badges = screen.getAllByTestId("count-badge");
  expect(badges.map((b) => b.textContent)).toEqual(["3", "9+"]);
  expect(badges[0].style.background).toBe("rgb(128, 0, 128)");
  expect(badges[0].style.color).toBe("rgb(255, 255, 255)");
});

test("when a page cannot count, the launcher carries the number of unread chats instead", async () => {
  show(view([entry("1", { unread_count: null }), entry("2", { unread_count: 4 })], { launcher: true, more: 2 }));
  render(<Heads />);
  await waitFor(() => expect(screen.getAllByTestId("count-badge").length).toBe(1));
  expect(screen.getByTestId("count-badge").textContent).toBe("4");
});

const PEEK = { account: "a1", thread: "1", top: 10, width: 240, side: "left" as const };
const LONG = `${"word ".repeat(30)}end`;

async function shown(next: InboxView) {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  show(next);
  render(<Heads />);
  await screen.findByRole("button", { name: /Open chat with Chat 1/ });
}

test("a new message shows beside its head, cut to 100 characters, and goes after a few seconds", async () => {
  await shown(view([entry("1", { snippet: LONG })], { peek: PEEK }));
  const bubble = screen.getByText(/^word word/);
  expect(bubble.textContent?.endsWith("…")).toBe(true);
  expect(Array.from(bubble.textContent ?? "").length).toBe(101);
  // Async advance: state updates and effects settle between the timers, as on a slow machine.
  await act(async () => { await vi.advanceTimersByTimeAsync(4900); });
  expect(runtime.invoke).not.toHaveBeenCalledWith("end_peek", expect.anything());
  await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
  expect(runtime.invoke).toHaveBeenCalledWith("end_peek", { account: "a1", thread: "1" });
});

test("a bubble kept until the head is opened is still there a minute later", async () => {
  await shown(view([entry("1")], { peek: PEEK, bubble: "until_opened" }));
  await act(async () => { await vi.advanceTimersByTimeAsync(60_000); });
  expect(runtime.invoke).not.toHaveBeenCalledWith("end_peek", expect.anything());
  expect(screen.getByText("hello")).toBeTruthy();
});

test("with the preview off there is no bubble, but a group's head wears the sender's picture", async () => {
  const sender = { name: "Bob", picture: null };
  await shown(view([entry("1", { group: true, sender })], { peek: { ...PEEK, width: 0 }, bubble: "off" }));
  expect(screen.queryByText("hello")).toBeNull();
  // The group would show the first letter of its name; the sender shows their own initial.
  expect(screen.getByText("B")).toBeTruthy();
  expect(screen.queryByText("C")).toBeNull();
  act(() => { vi.advanceTimersByTime(5100); });
  expect(runtime.invoke).toHaveBeenCalledWith("end_peek", { account: "a1", thread: "1" });
});

function press(target: Element) {
  const proto = HTMLElement.prototype as unknown as Record<string, unknown>;
  proto.setPointerCapture = () => {};
  proto.releasePointerCapture = () => {};
  fireEvent.pointerDown(target, { button: 0, clientX: 5, clientY: 5, pointerId: 1 });
  fireEvent.pointerUp(target, { button: 0, clientX: 5, clientY: 5, pointerId: 1 });
}

test("clicking a head opens its chat in the panel, and the head of the open chat is marked", async () => {
  show(view([entry("1"), entry("2")], { panel: ["a1", "2"] }));
  render(<Heads />);
  const first = await screen.findByRole("button", { name: /Open chat with Chat 1/ });
  const second = screen.getByRole("button", { name: /Open chat with Chat 2/ });
  expect(first.getAttribute("aria-pressed")).toBe("false");
  expect(second.getAttribute("aria-pressed")).toBe("true");
  press(first);
  expect(runtime.invoke).toHaveBeenCalledWith("open_panel", { account: "a1", thread: "1" });
  expect(runtime.invoke).not.toHaveBeenCalledWith("open_thread", expect.anything());
});

test("the launcher opens the panel of the chat last open, or the window when there is none", async () => {
  show(view([], { launcher: true, last: entry("9", { unread: false }) }));
  const { unmount } = render(<Heads />);
  press(await screen.findByRole("button", { name: "Open Mewsenger" }));
  expect(runtime.invoke).toHaveBeenCalledWith("open_panel", { account: "a1", thread: "9" });
  unmount();
  show(view([], { launcher: true, last: null }));
  render(<Heads />);
  press(await screen.findByRole("button", { name: "Open Mewsenger" }));
  expect(runtime.invoke).toHaveBeenCalledWith("heads_action", { action: "open" });
});

test("Enter or Space on a focused head opens its panel, and a mouse click is not counted twice", async () => {
  show(view([entry("1")]));
  render(<Heads />);
  const head = await screen.findByRole("button", { name: /Open chat with Chat 1/ });
  // A keyboard-made click has no pointer: its detail is 0.
  fireEvent.click(head, { detail: 0 });
  expect(runtime.invoke).toHaveBeenCalledWith("open_panel", { account: "a1", thread: "1" });
  runtime.invoke.mockClear();
  fireEvent.click(head, { detail: 1 });
  expect(runtime.invoke).not.toHaveBeenCalledWith("open_panel", expect.anything());
});

test("a click with no detail right after a press is the same click, not a key: the panel is asked for once", async () => {
  show(view([entry("1")]));
  render(<Heads />);
  const head = await screen.findByRole("button", { name: /Open chat with Chat 1/ });
  press(head);
  fireEvent.click(head, { detail: 0 });
  expect(runtime.invoke.mock.calls.filter(([command]) => command === "open_panel").length).toBe(1);
});
