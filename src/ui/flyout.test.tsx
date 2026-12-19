// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Flyout } from "./flyout";

const mock = vi.hoisted(() => ({
  invoke: vi.fn(),
  push: undefined as ((event: { payload: unknown }) => void) | undefined,
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mock.invoke, isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (_name: string, handler: (event: { payload: unknown }) => void) => {
    mock.push = handler;
    return Promise.resolve(() => {});
  },
}));

const entry = (overrides = {}) => ({
  account: "a1", account_name: "Mew", thread: "5", title: "Minh Anh", snippet: "Tối nay đi ăn không?",
  picture: null, at: Date.now() - 120_000, group: false, ...overrides,
});

beforeEach(() => {
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  mock.invoke.mockReset().mockImplementation((command: string) =>
    command === "list_inbox"
      ? Promise.resolve({ entries: [entry(), entry({ thread: "6", title: "Team", group: true })], more: 0 })
      : Promise.resolve());
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

test("lists the unread chats and opens the one that is clicked", async () => {
  const user = userEvent.setup();
  render(<Flyout />);
  await screen.findByText("Minh Anh");
  expect(screen.getByText("Unread (2)")).toBeTruthy();
  expect(screen.getAllByText("Tối nay đi ăn không?")).toHaveLength(2);
  await user.click(screen.getByRole("button", { name: "Open chat with Minh Anh" }));
  expect(mock.invoke).toHaveBeenCalledWith("open_thread", { account: "a1", thread: "5" });
});

test("shows the empty state, and follows changes the app pushes", async () => {
  mock.invoke.mockImplementation((command: string) =>
    Promise.resolve(command === "list_inbox" ? { entries: [], more: 0 } : undefined));
  render(<Flyout />);
  await screen.findByText("No unread chats");
  act(() => mock.push!({ payload: { entries: [entry({ title: "Lan" })], more: 0 } }));
  await waitFor(() => expect(screen.getByText("Lan")).toBeTruthy());
  expect(screen.queryByText("No unread chats")).toBeNull();
});

test("a chat without a snippet still shows, and Open Mewsenger asks the app to show the window", async () => {
  mock.invoke.mockImplementation((command: string) =>
    Promise.resolve(command === "list_inbox" ? { entries: [entry({ snippet: "" })], more: 0 } : undefined));
  const user = userEvent.setup();
  render(<Flyout />);
  await screen.findByText("Minh Anh");
  await user.click(screen.getByRole("button", { name: "Open Mewsenger" }));
  expect(mock.invoke).toHaveBeenCalledWith("flyout_action", { action: "open" });
});
