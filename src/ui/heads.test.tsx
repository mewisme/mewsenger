// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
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
afterEach(cleanup);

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
