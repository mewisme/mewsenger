import assert from 'node:assert/strict';
import { JSDOM } from 'jsdom';
import { afterEach, test } from 'vitest';
import { part } from './inject-source.mjs';

const open = [];
afterEach(() => { for (const window of open.splice(0)) window.close(); });
const settle = (ms = 200) => new Promise((resolve) => setTimeout(resolve, ms));

// A message with its hover toolbar beside it, as a sibling inside one wrapper.
const PAGE = `
  <div role="main">
    <div id="wrap">
      <div role="toolbar"><div role="button" aria-label="React"></div><div role="button" aria-label="Reply"></div><div role="button" aria-haspopup="menu" id="more" aria-label="More"></div></div>
      <div data-message-id="m1" id="m1">
        <div dir="auto"><span id="text">Hello world</span> <a href="https://example.com">a link</a></div>
        <blockquote><div dir="auto">quoted words</div></blockquote>
      </div>
    </div>
    <div data-message-id="m2" id="m2"><div dir="auto"><span>😀</span></div></div>
    <div contenteditable="true" role="textbox" id="composer"><div dir="auto"><span id="typed">typing here</span></div></div>
  </div>
  <div id="outside"><div dir="auto"><span id="list">chat list text</span></div></div>`;

function load(prefs, invoke) {
  const dom = new JSDOM(`<!doctype html><body>${PAGE}</body>`, { runScripts: 'outside-only', url: 'https://www.messenger.com/t/1' });
  const { window } = dom;
  open.push(window);
  window.__MEW_PREFS = prefs;
  window.pageFailed = () => {};
  const calls = [];
  window.__TAURI_INTERNALS__ = { invoke: async (command, args) => { calls.push([command, [...args.texts]]); return invoke(args.texts); } };
  window.eval(`(() => {\n${['24-dom.js', '26-prefs.js', '59-translate.js'].map(part).join('\n')}\n})();`);
  return { window, calls, document: window.document };
}
const button = (document) => document.querySelector('[data-mew-translate]');
const shown = (document) => !!button(document) && button(document).style.display !== 'none';
const click = (window, el) => el.dispatchEvent(new window.MouseEvent('click', { bubbles: true, cancelable: true }));
const shout = (texts) => texts.map((text) => `[${text.toUpperCase()}]`);

// Presses the message's "..." button and draws Messenger's menu, as the page does.
async function openMenu(window, document) {
  click(window, document.getElementById('more'));
  document.querySelector('[role=menu]')?.remove();
  const menu = document.createElement('div');
  menu.setAttribute('role', 'menu');
  menu.getBoundingClientRect = () => ({ left: 0, top: 0, right: 100, bottom: 100, width: 100, height: 100 });
  menu.innerHTML = '<div role="menuitem" aria-label="Forward" tabindex="0"><i></i><span dir="auto">Forward</span><div data-visualcompletion="ignore"></div></div><div role="menuitem" aria-label="Remove"><span>Remove</span></div>';
  document.body.append(menu);
  await settle(30);
  return menu;
}
const ours = (document) => document.querySelector('[data-mew-tr-item]');
const select = (window, node, start, end) => {
  const range = window.document.createRange();
  range.setStart(node, start);
  range.setEnd(node, end);
  const selection = window.getSelection();
  selection.removeAllRanges();
  selection.addRange(range);
  window.document.dispatchEvent(new window.Event('selectionchange'));
};

test('nothing is offered unless translation is turned on', async () => {
  const { window, document } = load({}, shout);
  select(window, document.getElementById('text').firstChild, 0, 5);
  await settle();
  assert.equal(shown(document), false);
  await openMenu(window, document);
  assert.equal(ours(document), null);
});

test('the selection button is offered on message text only, not in the message box or the chat list', async () => {
  const { window, document } = load({ translate: true }, shout);
  select(window, document.getElementById('text').firstChild, 0, 5);
  await settle();
  assert.equal(shown(document), true);
  select(window, document.getElementById('typed').firstChild, 0, 3);
  await settle();
  assert.equal(shown(document), false);
  select(window, document.getElementById('text').firstChild, 0, 5);
  await settle();
  select(window, document.getElementById('list').firstChild, 0, 3);
  await settle();
  assert.equal(shown(document), false);
});

test('the selection button sits just after the end of the selection', async () => {
  const { window, document } = load({ translate: true }, shout);
  window.Range.prototype.getClientRects = () => [
    { left: 10, right: 200, top: 20, bottom: 36, width: 190, height: 16 },
    { left: 10, right: 60, top: 40, bottom: 56, width: 50, height: 16 },
  ];
  select(window, document.getElementById('text').firstChild, 0, 5);
  await settle();
  assert.equal(button(document).style.left, '64px');
  assert.equal(button(document).style.top, '58px');
});

test('the "..." menu of a message gets a translate item that looks like its first item', async () => {
  const { window, document } = load({ translate: true }, shout);
  const menu = await openMenu(window, document);
  const item = ours(document);
  assert.ok(item, 'item added');
  assert.equal(item.nextElementSibling, menu.querySelector('[aria-label="Forward"]'), 'in front of the first item');
  assert.equal(item.getAttribute('role'), 'menuitem');
  assert.equal(item.getAttribute('aria-label'), null);
  assert.equal(item.textContent, 'Translate message');
  assert.equal(item.querySelectorAll('svg path').length, 1, 'its icon replaced');
});

test('the menu item lights up under the pointer like the others do', async () => {
  const { window, document } = load({ translate: true }, shout);
  await openMenu(window, document);
  const item = ours(document);
  const layer = item.querySelector('[data-visualcompletion="ignore"]');
  assert.equal(layer.getAttribute('style'), null);
  item.dispatchEvent(new window.MouseEvent('mouseenter'));
  assert.match(layer.getAttribute('style'), /inset: 0px/);
  assert.match(layer.getAttribute('style'), /opacity: 1/);
  item.dispatchEvent(new window.MouseEvent('mouseleave'));
  assert.equal(layer.getAttribute('style'), null);
});

test('the selection button appears when the mouse is let go, at the end of the selection, not at the pointer', async () => {
  const { window, document } = load({ translate: true }, shout);
  const node = document.getElementById('text').firstChild;
  const mouse = (type, x, y) => document.dispatchEvent(new window.MouseEvent(type, { bubbles: true, clientX: x, clientY: y, button: 0, buttons: type === 'mouseup' ? 0 : 1 }));
  window.Range.prototype.getClientRects = () => [{ left: 10, right: 90, top: 20, bottom: 36, width: 80, height: 16 }];
  mouse('mousedown', 100, 50);
  select(window, node, 0, 5);
  mouse('mousemove', 200, 60);
  await settle();
  assert.equal(shown(document), false, 'nothing while the button is held');
  mouse('mouseup', 200, 60);
  await settle();
  assert.equal(button(document).style.left, '94px');
  assert.equal(button(document).style.top, '38px');
  mouse('mousemove', 400, 300);
  await settle();
  assert.equal(button(document).style.left, '94px', 'it does not follow the pointer afterwards');
  assert.equal(button(document).style.top, '38px');
  // A drag the other way ends in the same place: the end of the selection.
  mouse('mousedown', 300, 50);
  select(window, node, 0, 6);
  mouse('mousemove', 220, 60);
  mouse('mouseup', 220, 60);
  await settle();
  assert.equal(button(document).style.left, '94px');
  assert.equal(button(document).style.top, '38px');
});

test('a press that starts dragging selected text still ends with the button, though no mouseup comes', async () => {
  const { window, document } = load({ translate: true }, shout);
  const node = document.getElementById('text').firstChild;
  window.Range.prototype.getClientRects = () => [{ left: 10, right: 90, top: 20, bottom: 36, width: 80, height: 16 }];
  select(window, node, 0, 5);
  await settle();
  document.dispatchEvent(new window.MouseEvent('mousedown', { bubbles: true, button: 0, buttons: 1 }));
  assert.equal(shown(document), false);
  document.dispatchEvent(new window.Event('dragend', { bubbles: true }));
  await settle();
  assert.equal(shown(document), true);
  // A mouse that is no longer down (its mouseup went elsewhere) is let go too.
  document.dispatchEvent(new window.MouseEvent('mousedown', { bubbles: true, button: 0, buttons: 1 }));
  assert.equal(shown(document), false);
  document.dispatchEvent(new window.MouseEvent('mousemove', { bubbles: true, buttons: 0 }));
  await settle();
  assert.equal(shown(document), true);
});

test('the menu item translates the whole message without its links or quoted reply, and shows the original', async () => {
  const { window, document, calls } = load({ translate: true }, shout);
  await openMenu(window, document);
  click(window, ours(document));
  await settle(30);
  assert.deepEqual(calls, [['translate_text', ['Hello world']]]);
  assert.equal(document.getElementById('text').textContent, '[HELLO WORLD]');
  assert.equal(document.querySelector('#m1 a').textContent, 'a link');
  assert.equal(document.querySelector('#m1 blockquote').textContent, 'quoted words');
  assert.equal(shown(document), false, 'no button left once it is done');
  await openMenu(window, document);
  assert.equal(ours(document).textContent, 'Show original');
  click(window, ours(document));
  assert.equal(document.getElementById('text').textContent, 'Hello world');
  assert.equal(calls.length, 1, 'restoring asks nobody');
});

test('menus of other buttons and of other messages are left alone', async () => {
  const { window, document } = load({ translate: true }, shout);
  click(window, document.querySelector('[aria-label=React]'));
  const menu = document.createElement('div');
  menu.setAttribute('role', 'menu');
  menu.getBoundingClientRect = () => ({ width: 100, height: 100 });
  menu.innerHTML = '<div role="menuitem">x</div>';
  document.body.append(menu);
  await settle(30);
  assert.equal(ours(document), null);
});

test('text drawn in a box of a pixel or two is not sent', async () => {
  const { window, document, calls } = load({ translate: true }, shout);
  const name = document.createElement('span');
  name.setAttribute('dir', 'auto');
  name.textContent = 'Sender Name';
  document.getElementById('m1').prepend(name);
  name.getClientRects = () => [{}];
  name.getBoundingClientRect = () => ({ width: 1, height: 1, left: 0, top: 0, right: 1, bottom: 1 });
  await openMenu(window, document);
  click(window, ours(document));
  await settle(30);
  assert.deepEqual(calls, [['translate_text', ['Hello world']]]);
  assert.equal(name.textContent, 'Sender Name');
});

test('a selection inside one message is the only part translated', async () => {
  const { window, document, calls } = load({ translate: true }, shout);
  const node = document.getElementById('text').firstChild;
  select(window, node, 6, 11);
  await settle();
  assert.equal(button(document).title, 'Translate selection');
  click(window, button(document));
  await settle(30);
  assert.deepEqual(calls, [['translate_text', ['world']]]);
  assert.equal(node.data, 'Hello [WORLD]');
});

test('a failed translation leaves the text alone and says why on the button', async () => {
  const { window, document } = load({ translate: true }, () => { throw new Error('could not reach Google Translate'); });
  await openMenu(window, document);
  click(window, ours(document));
  await settle(30);
  assert.equal(document.getElementById('text').textContent, 'Hello world');
  assert.equal(button(document).title, 'could not reach Google Translate');
  assert.equal(button(document).getAttribute('data-state'), 'error');
});

test('turning translation off puts the original text back', async () => {
  const { window, document } = load({ translate: true }, shout);
  await openMenu(window, document);
  click(window, ours(document));
  await settle(30);
  window.__mewApplyPrefs({ translate: false });
  assert.equal(document.getElementById('text').textContent, 'Hello world');
  assert.equal(shown(document), false);
});
