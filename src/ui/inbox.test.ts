import { expect, test } from "vitest";
import { translate } from "@/i18n";
import { accountHue, badgeLabel, chatTitle, clipPreview, initials, ringBackground, timeAgo, type InboxEntry } from "./inbox";

const t = (key: Parameters<typeof translate>[1], values?: Record<string, string | number>) => translate("en", key, values);

test("initials take the first and last word, or the one letter of a single name", () => {
  expect(initials("Minh Anh")).toBe("MA");
  expect(initials("Nguyễn Văn An")).toBe("NA");
  expect(initials("bob")).toBe("B");
  expect(initials("   ")).toBe("");
});

test("a message age is shown in the largest whole unit", () => {
  const now = 10 * 24 * 3_600_000;
  expect(timeAgo(now - 20_000, now, t)).toBe("now");
  expect(timeAgo(now - 5 * 60_000, now, t)).toBe("5 min");
  expect(timeAgo(now - 3 * 3_600_000 - 1, now, t)).toBe("3 h");
  expect(timeAgo(now - 2 * 24 * 3_600_000, now, t)).toBe("2 d");
  expect(timeAgo(now + 5000, now, t)).toBe("now");
});

test("a chat without a name is called a conversation, and an account keeps one colour", () => {
  const entry = { title: "  " } as InboxEntry;
  expect(chatTitle(entry, t)).toBe("Conversation");
  expect(accountHue("a2")).toBe(accountHue("a2"));
  expect(accountHue("a2")).not.toBe(accountHue("a3"));
});

test("a ring is a solid colour, or colours blended along the chosen angle, or nothing", () => {
  const ring = {
    enabled: true, width: 3, angle: 90, count: 3,
    colors: [[255, 0, 0], [0, 255, 0], [0, 0, 255]] as [number, number, number][],
  } as unknown as import("./preferences").Ring;
  expect(ringBackground(ring)).toBe("linear-gradient(90deg, rgb(255 0 0), rgb(0 255 0), rgb(0 0 255))");
  expect(ringBackground({ ...ring, count: 1 })).toBe("rgb(255 0 0)");
  expect(ringBackground({ ...ring, count: 2, angle: 270 })).toBe("linear-gradient(270deg, rgb(255 0 0), rgb(0 255 0))");
  expect(ringBackground({ ...ring, enabled: false })).toBeNull();
  expect(ringBackground({ ...ring, width: 0 })).toBeNull();
});

test("the count on a head stops at 9+", () => {
  expect(badgeLabel(9)).toBe("9");
  expect(badgeLabel(10)).toBe("9+");
});

test("a preview keeps 100 characters whole, folds white space and never splits an emoji or an accent", () => {
  expect(clipPreview("a".repeat(100))).toBe("a".repeat(100));
  expect(clipPreview("a".repeat(101))).toBe(`${"a".repeat(100)}…`);
  const family = "👨‍👩‍👧";
  expect(clipPreview(`${"a".repeat(99)}${family}b`)).toBe(`${"a".repeat(99)}${family}…`);
  expect(clipPreview("a\n  b")).toBe("a b");
  const accented = "e\u0301".repeat(100);
  expect(clipPreview(accented)).toBe(accented);
});
