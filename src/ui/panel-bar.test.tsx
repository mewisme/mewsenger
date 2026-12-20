// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { PanelBar } from "./panel-bar";

const runtime = vi.hoisted(() => ({ invoke: vi.fn(), listen: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: runtime.invoke, isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: runtime.listen }));

beforeEach(() => {
  runtime.invoke.mockReset().mockResolvedValue(undefined);
  runtime.listen.mockReset().mockImplementation(() => Promise.resolve(() => {}));
});
afterEach(cleanup);

test("the bar names the chat, follows a change of chat, and its buttons expand or close the panel", () => {
  render(<PanelBar initial={{ account: "a1", thread: "5", title: "Minh Anh" }} />);
  expect(screen.getByText("Minh Anh")).toBeTruthy();
  const changed = runtime.listen.mock.calls.find(([name]) => name === "panel-changed")![1] as
    (event: { payload: unknown }) => void;
  act(() => changed({ payload: { account: "a1", thread: "6", title: "Bob" } }));
  expect(screen.getByText("Bob")).toBeTruthy();

  fireEvent.click(screen.getByRole("button", { name: "Open in full window" }));
  expect(runtime.invoke).toHaveBeenCalledWith("panel_action", { action: "expand" });
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  expect(runtime.invoke).toHaveBeenCalledWith("panel_action", { action: "close" });
});

test("a chat without a name is called a conversation", () => {
  render(<PanelBar initial={{ account: "a1", thread: "5", title: "  " }} />);
  expect(screen.getByText("Conversation")).toBeTruthy();
});
