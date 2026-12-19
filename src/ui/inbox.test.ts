import { expect, test } from "vitest";
import { translate } from "@/i18n";
import { accountHue, chatTitle, initials, timeAgo, type InboxEntry } from "./inbox";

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
