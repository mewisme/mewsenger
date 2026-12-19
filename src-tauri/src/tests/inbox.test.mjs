import assert from 'node:assert/strict';
import { test } from 'vitest';
import { createPage, facebookModules } from './page-harness.mjs';

const contacts = [{ id: 5, name: 'Minh Anh' }, { id: 6, name: 'Bob' }];

async function inboxPage(data) {
  const modules = {};
  const page = createPage({ modules });
  Object.assign(modules, facebookModules(page, data).modules);
  page.blur();
  await page.advance(4000);
  return page;
}
const inboxes = (page) => page.events.filter(({ event }) => event.kind === 'inbox').map(({ event }) => JSON.parse(JSON.stringify(event.items)));

test('unread chats are listed newest first with the name Messenger shows for them', async () => {
  const chats = [
    { threadKey: 5, threadType: 'one', unread: true, snippet: 'Tối nay đi ăn không?', lastActivityTimestampMs: 2000 },
    { threadKey: 70, threadType: 'group', threadName: 'Team', unread: true, snippet: 'deploy xong', lastActivityTimestampMs: 3000 },
    { threadKey: 6, threadType: 'one', unread: false, snippet: 'old', lastActivityTimestampMs: 4000 },
  ];
  const page = await inboxPage({ chats, contacts });
  const list = inboxes(page).at(-1);
  assert.deepEqual(list.map((item) => item.thread), ['70', '5']);
  assert.deepEqual(list.map((item) => item.title), ['Team', 'Minh Anh']);
  assert.deepEqual(list.map((item) => item.snippet), ['deploy xong', 'Tối nay đi ăn không?']);
  assert.deepEqual(list.map((item) => item.group), [true, false]);
  assert.deepEqual(list.map((item) => item.at), [3000, 2000]);
});

test('muted chats are not listed, and the list is not sent again while it is unchanged', async () => {
  const chats = [
    { threadKey: 5, threadType: 'one', unread: true, muteExpireTimeMs: 0, snippet: 'a', lastActivityTimestampMs: 1 },
    { threadKey: 6, threadType: 'one', unread: true, muteExpireTimeMs: -1, snippet: 'b', lastActivityTimestampMs: 2 },
  ];
  const page = await inboxPage({ chats, contacts });
  assert.deepEqual(inboxes(page).at(-1).map((item) => item.thread), ['5']);
  const before = inboxes(page).length;
  page.blur();
  await page.advance(10_000);
  assert.equal(inboxes(page).length, before);
});

test('text from a page is cut to what the app accepts and control characters go', async () => {
  const chats = [{
    threadKey: 5, threadType: 'one', unread: true, lastActivityTimestampMs: 1,
    snippet: `line\u0007one\n${'x'.repeat(500)}`,
  }];
  const page = await inboxPage({ chats, contacts });
  const [item] = inboxes(page).at(-1);
  assert.ok(item.snippet.length <= 300);
  assert.ok(!/[\x00-\x1f]/.test(item.snippet));
});

test('without the database the chat list rows still give a name and last message', async () => {
  const page = createPage();
  page.addThread('9', 'Chưa đọc', { texts: ['Lan', 'ok nhé'] });
  page.blur();
  await page.advance(4000);
  const list = inboxes(page).at(-1) ?? [];
  assert.deepEqual(list.map((item) => item.thread), ['9']);
  assert.deepEqual([list[0].title, list[0].snippet], ['Lan', 'ok nhé']);
});

test('while the window is away the page does not claim the focus, and the choice can turn that off', () => {
  const page = createPage();
  assert.equal(page.document.hasFocus(), true);
  page.window.__mewSetAway(true);
  assert.equal(page.document.hasFocus(), false);
  page.window.__mewSetAway(false);
  assert.equal(page.document.hasFocus(), true);
  page.applyPrefs({ stayUnseen: false });
  page.window.__mewSetAway(true);
  assert.equal(page.document.hasFocus(), true);
});

test('the raw payload of an encrypted chat is not shown as its last message', async () => {
  const chats = [
    { threadKey: 5, threadType: 'one', unread: true, lastActivityTimestampMs: 2, snippet: '2589625062##1170232642AQKkrA6r3pmxORcYjn24/NFDG=2589625062##1170232642' },
    { threadKey: 6, threadType: 'one', unread: true, lastActivityTimestampMs: 1, snippet: 'cost: 2 ## 3' },
  ];
  const page = await inboxPage({ chats, contacts });
  const list = inboxes(page).at(-1);
  assert.deepEqual(list.map((item) => item.snippet), ['', 'cost: 2 ## 3']);
});

test('the newest chats are sent too, read or not, with which of them are unread', async () => {
  const chats = [
    { threadKey: 5, threadType: 'one', unread: true, lastActivityTimestampMs: 3, snippet: 'new' },
    { threadKey: 6, threadType: 'one', unread: false, lastActivityTimestampMs: 2, snippet: 'old' },
    { threadKey: 70, threadType: 'group', threadName: 'Team', unread: false, lastActivityTimestampMs: 1, snippet: 'hi' },
  ];
  const page = await inboxPage({ chats, contacts });
  const event = page.events.map(({ event }) => event).filter((e) => e.kind === 'inbox').at(-1);
  const recent = JSON.parse(JSON.stringify(event.recent));
  assert.deepEqual(recent.map((c) => [c.thread, c.unread]), [['5', true], ['6', false], ['70', false]]);
  assert.deepEqual(recent.map((c) => c.title), ['Minh Anh', 'Bob', 'Team']);
  assert.deepEqual(JSON.parse(JSON.stringify(event.items)).map((c) => c.thread), ['5']);
});

test('the chat open in the page is reported once, with its name and whether it is a group', async () => {
  const modules = {};
  const page = createPage({ modules, url: 'https://www.messenger.com/t/70' });
  const chats = [
    { threadKey: 70, threadType: 'group', threadName: 'Team', unread: false, lastActivityTimestampMs: 1, snippet: 'hi' },
  ];
  Object.assign(modules, facebookModules(page, { chats, contacts }).modules);
  page.blur();
  await page.advance(6000);
  const reported = page.events.map(({ event }) => event).filter((e) => e.kind === 'active_chat');
  assert.equal(reported.length, 1);
  assert.deepEqual(JSON.parse(JSON.stringify(reported[0])), {
    kind: 'active_chat', thread: '70', title: 'Team', picture: null, group: true,
  });
});
