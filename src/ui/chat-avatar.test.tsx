// @vitest-environment jsdom
import { afterEach, expect, test } from "vitest";
import { cleanup, render } from "@testing-library/react";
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
