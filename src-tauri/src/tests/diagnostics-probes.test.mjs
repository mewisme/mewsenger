import assert from 'node:assert/strict';
import vm from 'node:vm';
import { test } from 'vitest';
import { part } from './inject-source.mjs';
import { site } from './site-fixture.mjs';

// Only the parts the probes build on, joined as build.rs joins them.
const script = `(() => {\n${['00-guard', '20-top-frame', '22-ipc', '24-dom', '26-prefs', '30-fb-modules', '99-diagnostics']
  .map((name) => part(`${name}.js`).trimEnd() + '\n')
  .join('')}})();\n`;

const element = ({ width = 100, attributes = {}, value = '' } = {}) => ({
  value,
  getBoundingClientRect: () => ({ width }),
  getAttribute: (name) => attributes[name] ?? null,
  closest: () => ({}),
  querySelector: () => null,
});

// A signed-in chat page described by what each selector finds.
function probePage({ url = 'https://www.messenger.com/t/1', user = '42', found = () => [], panel = false } = {}) {
  const clock = { now: 1_000_000 };
  const state = { online: true, hidden: false, found };
  const events = [];
  let interval = null;
  const location = new URL(url);
  const window = {
    addEventListener() {},
    setInterval: (cb) => { interval = cb; return 1; },
    require: (name) => (name === 'CurrentUserInitialData' ? { USER_ID: user } : undefined),
    __MEW_SITE__: site,
    __TAURI_INTERNALS__: {
      invoke: (name, { event }) => { events.push(JSON.parse(JSON.stringify(event))); return Promise.resolve(); },
    },
  };
  window.top = window;
  const document = {
    get hidden() { return state.hidden; },
    documentElement: { clientWidth: 380, hasAttribute: () => panel },
    querySelectorAll: (selector) => state.found(selector),
    querySelector: (selector) => state.found(selector)[0] ?? null,
    addEventListener() {},
  };
  class FakeDate extends Date { static now() { return clock.now; } }
  vm.runInNewContext(script, {
    window, document, location, Date: FakeDate, URL,
    navigator: { get onLine() { return state.online; } },
    MutationObserver: class { observe() {} },
    setTimeout() {}, clearTimeout() {},
  });
  return {
    state,
    events,
    // The 30 s timer, fired as the clock passes.
    ticks(count) {
      for (let i = 0; i < count; i += 1) {
        clock.now += 30_000;
        interval();
      }
    },
  };
}

const rows = [element(), element(), element()];
const listWithoutLinks = (selector) => (selector === '[role="navigation"] [role="row"]' ? rows : []);
const mismatch = (feature) => ({ kind: 'diag', what: 'dom_mismatch', feature });

test('a list with rows but no chat links is reported once, after it held for 30 s', () => {
  const page = probePage({ found: listWithoutLinks });
  page.ticks(2);
  assert.deepEqual(page.events, [], 'not yet: first seen only just now');
  page.ticks(1);
  assert.deepEqual(page.events, [mismatch('chat_list')]);
  page.ticks(5);
  assert.equal(page.events.length, 1);
});

test('no report when signed out, on a checkpoint, offline, hidden or with a dialog open', () => {
  const signedOut = probePage({ user: '0', found: listWithoutLinks });
  const checkpoint = probePage({ url: 'https://www.messenger.com/checkpoint/1', found: listWithoutLinks });
  const offline = probePage({ found: listWithoutLinks });
  offline.state.online = false;
  const hidden = probePage({ found: listWithoutLinks });
  hidden.state.hidden = true;
  const dialog = probePage({
    found: (selector) => (selector === '[role="dialog"]' ? [element()] : listWithoutLinks(selector)),
  });
  for (const page of [signedOut, checkpoint, offline, hidden, dialog]) {
    page.ticks(10);
    assert.deepEqual(page.events, []);
  }
});

test('a condition that goes away before the second check is not reported', () => {
  const page = probePage({ found: listWithoutLinks });
  page.ticks(2);
  page.state.found = () => [];
  page.ticks(1);
  page.state.found = listWithoutLinks;
  page.ticks(1);
  assert.deepEqual(page.events, []);
});

test('a box in the chat that composer() does not know is reported; a chat without one is not', () => {
  const unknown = probePage({
    found: (selector) => (selector.startsWith('[role="main"] [contenteditable]:not') ? [element()] : []),
  });
  unknown.ticks(3);
  assert.deepEqual(unknown.events, [mismatch('composer')]);

  const readOnly = probePage();
  readOnly.ticks(10);
  assert.deepEqual(readOnly.events, []);
});

const openChat = (extra) => (selector) => (selector.includes('data-lexical-editor') ? [element()] : extra[selector] ?? []);

test('an open chat without a message log is reported; a loading one is not', () => {
  const page = probePage({ found: openChat({}) });
  page.ticks(3);
  assert.deepEqual(page.events, [mismatch('message_list')]);

  const loading = probePage({ found: openChat({ '[role="main"] [data-visualcompletion="loading-state"]': [element()] }) });
  loading.ticks(10);
  assert.deepEqual(loading.events, []);
});

test('a conversation that does not fill the chat panel is reported', () => {
  const found = (width) => openChat({
    '[role="main"]': [element({ width })],
    '[role="main"] [role="log"]': [element()],
  });
  const narrow = probePage({ panel: true, found: found(200) });
  narrow.ticks(3);
  assert.deepEqual(narrow.events, [mismatch('panel_layout')]);
  const full = probePage({ panel: true, found: found(380) });
  full.ticks(10);
  assert.deepEqual(full.events, []);
});
