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

test('the unread count is the messages from others after the read mark', async () => {
  const chats = [{ threadKey: 5, threadType: 'one', unread: true, snippet: 'hi', lastActivityTimestampMs: 200, lastReadWatermarkTimestampMs: 100 }];
  const messages = [
    { threadKey: 5, senderId: 5, timestampMs: 150 }, { threadKey: 5, senderId: 5, timestampMs: 160 },
    { threadKey: 5, senderId: 5, timestampMs: 170 }, { threadKey: 5, senderId: 9, timestampMs: 180 },
    { threadKey: 5, senderId: 5, timestampMs: 90 }, { threadKey: 6, senderId: 6, timestampMs: 150 },
  ];
  const page = await inboxPage({ chats, contacts, messages, me: '9' });
  const [item] = inboxes(page).at(-1);
  assert.equal(item.unread_count, 3);
  assert.equal(item.sender, null);
});

test('a group names the sender of its newest message', async () => {
  const chats = [{ threadKey: 70, threadType: 'group', threadName: 'Team', unread: true, snippet: 'ok', lastActivityTimestampMs: 300, lastReadWatermarkTimestampMs: 100 }];
  const messages = [
    { threadKey: 70, senderId: 5, timestampMs: 150 }, { threadKey: 70, senderId: 6, timestampMs: 250 },
    { threadKey: 70, senderId: 9, timestampMs: 280 },
  ];
  const page = await inboxPage({ chats, contacts, messages, me: '9' });
  const [item] = inboxes(page).at(-1);
  assert.equal(item.unread_count, 2);
  assert.equal(item.sender.name, 'Bob');
});

test('without messages the sender is read from the preview and the count is unknown', async () => {
  const chats = [{ threadKey: 70, threadType: 'group', threadName: 'Team', unread: true, snippet: 'Bob: hi', lastActivityTimestampMs: 300 }];
  const participants = [{ threadKey: 70, senderId: 6, contactId: 6 }];
  const page = await inboxPage({ chats, contacts, participants });
  const [item] = inboxes(page).at(-1);
  assert.equal(item.unread_count, null);
  assert.equal(item.sender.name, 'Bob');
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

test('a chat is drawn with the picture of the person it is with, also when it is encrypted', async () => {
  const modules = {};
  const page = createPage({ modules });
  const people = [
    { id: 5, name: 'Minh Anh', small: 'https://cdn.example/small-5.jpg' },
    { id: 8, name: 'Lan', large: 'https://cdn.example/large-8.jpg' },
  ];
  const chats = [
    // Keyed by the other person.
    { threadKey: 5, threadType: 'one', unread: true, lastActivityTimestampMs: 3, snippet: 'a' },
    // An encrypted chat has a key of its own; the person is a participant.
    { threadKey: 90, threadType: 'one', unread: true, lastActivityTimestampMs: 2, snippet: 'b' },
  ];
  const participants = [{ threadKey: 90, senderId: 8, contactId: 8 }];
  const fb = facebookModules(page, { chats, contacts: people, participants });
  Object.assign(modules, fb.modules, {
    CurrentUserInitialData: { USER_ID: '1' },
    getLSMediaContactProfilePictureUrl: (contact) => contact.small ?? null,
    getLSMediaContactProfilePictureLargeUrl: (contact) => contact.large ?? null,
  });
  page.blur();
  await page.advance(4000);
  const list = inboxes(page).at(-1);
  assert.deepEqual(list.map((item) => [item.thread, item.title, item.picture]), [
    ['5', 'Minh Anh', 'https://cdn.example/small-5.jpg'],
    ['90', 'Lan', 'https://cdn.example/large-8.jpg'],
  ]);
});

test('pictures are drawn small by the page, once each, and sent as JPEG data', async () => {
  const modules = {};
  let fetched = 0;
  const globals = {
    fetch: async () => { fetched += 1; return { ok: true, blob: async () => ({}) }; },
    createImageBitmap: async () => ({ width: 200, height: 100 }),
  };
  const page = createPage({ modules, globals });
  const drawn = [];
  page.document.createElement = () => ({
    getContext: () => ({ drawImage: (...args) => drawn.push(args.slice(1)) }),
    toDataURL: (type) => `data:${type};base64,QUJD`,
  });
  const people = [{ id: 5, name: 'Minh Anh', small: 'https://cdn.example/a.jpg' }];
  const chats = [{ threadKey: 5, threadType: 'one', unread: true, lastActivityTimestampMs: 2, snippet: 'a' }];
  Object.assign(modules, facebookModules(page, { chats, contacts: people }).modules, {
    getLSMediaContactProfilePictureUrl: (contact) => contact.small,
  });
  page.blur();
  await page.advance(4000);
  const event = page.events.map(({ event }) => event).filter((e) => e.kind === 'inbox').at(-1);
  assert.equal(event.items[0].picture, 'data:image/jpeg;base64,QUJD');
  assert.equal(event.recent[0].picture, 'data:image/jpeg;base64,QUJD');
  assert.equal(fetched, 1, 'the same address is fetched once');
  // The centre square of the wider picture is what gets drawn.
  assert.deepEqual(drawn[0].slice(0, 4), [50, 0, 100, 100]);
});

function drawingPage(people, chats) {
  const modules = {};
  const fetchedUrls = [];
  const globals = {
    fetch: async (url) => { fetchedUrls.push(url); return { ok: true, blob: async () => ({}) }; },
    createImageBitmap: async () => ({ width: 100, height: 100 }),
  };
  const page = createPage({ modules, globals });
  page.document.createElement = () => ({
    getContext: () => ({ drawImage: () => {} }),
    toDataURL: (type) => `data:${type};base64,QUJD`,
  });
  Object.assign(modules, facebookModules(page, { chats, contacts: people }).modules, {
    getLSMediaContactProfilePictureUrl: (contact) => contact.small,
  });
  return { page, fetchedUrls };
}
const lastInbox = (page) => page.events.map(({ event }) => event).filter((e) => e.kind === 'inbox').at(-1);

test('a signed picture address longer than 500 characters is still drawn', async () => {
  const url = `https://cdn.example/p.jpg?sig=${'a'.repeat(700)}`;
  const { page, fetchedUrls } = drawingPage(
    [{ id: 5, name: 'Minh Anh', small: url }],
    [{ threadKey: 5, threadType: 'one', unread: true, lastActivityTimestampMs: 2, snippet: 'a' }]);
  page.blur();
  await page.advance(4000);
  assert.deepEqual(fetchedUrls, [url]);
  assert.equal(lastInbox(page).items[0].picture, 'data:image/jpeg;base64,QUJD');
  assert.equal(lastInbox(page).recent[0].picture, 'data:image/jpeg;base64,QUJD');
});

test('a chat keeps the picture drawn for it when the database stops giving one', async () => {
  const people = [{ id: 5, name: 'Minh Anh', small: 'https://cdn.example/a.jpg' }];
  const chats = [{ threadKey: 5, threadType: 'one', unread: true, lastActivityTimestampMs: 2, snippet: 'a' }];
  const { page } = drawingPage(people, chats);
  page.blur();
  await page.advance(4000);
  assert.equal(lastInbox(page).items[0].picture, 'data:image/jpeg;base64,QUJD');
  people[0].small = null;
  chats[0].snippet = 'b';
  page.blur();
  await page.advance(4000);
  assert.equal(lastInbox(page).items[0].snippet, 'b');
  assert.equal(lastInbox(page).items[0].picture, 'data:image/jpeg;base64,QUJD');
});
