// @vitest-environment jsdom
import { afterEach, expect, test, vi } from "vitest";
import { cleanup, render, waitFor } from "@testing-library/react";
import { ChatAvatar } from "./chat-avatar";

afterEach(cleanup);

test("a person without a picture shows their initials, a group the first letter on a color", () => {
  const person = render(<ChatAvatar title="Minh Anh" picture={null} />);
  expect(person.container.textContent).toBe("MA");
  expect(person.container.querySelector("img")).toBeNull();
  cleanup();
  const group = render(<ChatAvatar title="Team" picture={null} group />);
  expect(group.container.querySelector("img")).toBeNull();
  expect(group.container.textContent).toBe("T");
  expect((group.container.querySelector("span span") as HTMLElement).style.backgroundColor).not.toBe("");
  cleanup();
  const emoji = render(<ChatAvatar title="🎉 Party" picture={null} group />);
  expect(emoji.container.textContent).toBe("🎉");
});

test("an avatar always has a solid background of its own", () => {
  const { container } = render(<ChatAvatar title="Minh Anh" picture="https://example.com/p.jpg" size={48} />);
  const root = container.firstElementChild as HTMLElement;
  expect(root.className).toContain("bg-secondary");
  expect(root.className).not.toMatch(/bg-\w+\/\d+/);
  expect(root.style.width).toBe("48px");
});

test("a drawn picture that has loaded once is shown at once when its chat head mounts again", async () => {
  class LoadingImage extends EventTarget {
    referrerPolicy = "";
    crossOrigin: string | null = null;
    complete = false;
    naturalWidth = 0;
    set src(_value: string) {
      queueMicrotask(() => {
        this.complete = true;
        this.naturalWidth = 1;
        this.dispatchEvent(new Event("load"));
      });
    }
  }
  vi.stubGlobal("Image", LoadingImage);
  try {
    const picture = "data:image/jpeg;base64,QUJD";
    const first = render(<ChatAvatar title="Minh Anh" picture={picture} />);
    expect(first.container.textContent).toBe("MA");
    await waitFor(() => expect(first.container.querySelector("img")).not.toBeNull());
    cleanup();
    const again = render(<ChatAvatar title="Minh Anh" picture={picture} />);
    expect(again.container.querySelector("img")?.getAttribute("src")).toBe(picture);
    expect(again.container.textContent).toBe("");
  } finally {
    vi.unstubAllGlobals();
  }
});
