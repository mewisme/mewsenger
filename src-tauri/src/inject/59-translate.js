// Translating message text (Settings: translate):
//  - while text inside one message is selected, a small floating button sits
//    at the end of the selection and translates the selected text;
//  - the menu behind a message's "..." button gets a "Translate message" item
//    that translates all the text of that message (and "Show original" once it
//    has been). The floating button then only shows progress or an error, on the
//    bubble corner away from the avatar.
// Only text in a chat bubble counts: not the message box, the chat list, links,
// quoted replies or buttons. The translation is done by the app (the
// translate_text command, Google Translate) and written over the text nodes
// in this page only; the chat itself is not changed. A translated message
// remembers its original text.
const TR_ROW = '[role="main"] [data-message-id]';
const TR_SKIP = 'a[href], blockquote, [role="toolbar"], [role="button"], button, input, textarea, [contenteditable="true"], script, style';
const TR_SIZE = 24;
// Material icons (24x24): translate, undo and warning; the spinner is drawn in CSS.
const TR_ICONS = {
  translate: 'M12.87 15.07l-2.54-2.51.03-.03A17.52 17.52 0 0014.07 6H17V4h-7V2H8v2H1v1.99h11.17C11.5 7.92 10.44 9.75 9 11.35 8.07 10.32 7.3 9.19 6.69 8h-2c.73 1.63 1.73 3.17 2.98 4.56l-5.09 5.02L4 19l5-5 3.11 3.11.76-2.04zM18.5 10h-2L12 22h2l1.12-3h4.75L21 22h2l-4.5-12zm-2.62 7l1.62-4.33L19.12 17h-3.24z',
  undo: 'M12.5 8c-2.65 0-5.05.99-6.9 2.6L2 7v9h9l-3.62-3.62c1.39-1.16 3.16-1.88 5.12-1.88 3.54 0 6.55 2.31 7.6 5.5l2.37-.78C21.08 11.03 17.15 8 12.5 8z',
  error: 'M1 21h22L12 2 1 21zm12-3h-2v-2h2v2zm0-4h-2v-4h2v4z',
};
const TR_CSS = `
.mew-tr{all:initial;position:fixed;z-index:2147483647;display:none;box-sizing:border-box;width:${TR_SIZE}px;height:${TR_SIZE}px;padding:3px;
  border-radius:50%;cursor:pointer;color:#fff;background:rgba(28,28,30,.94);border:1px solid rgba(255,255,255,.18);
  box-shadow:0 2px 8px rgba(0,0,0,.4);user-select:none;
  transition:background-color .15s ease,transform .15s ease;animation:mew-tr-in .14s ease-out}
.mew-tr:hover{background:#0866ff;transform:scale(1.08)}
.mew-tr:active{transform:scale(.94)}
.mew-tr:focus-visible{outline:2px solid #fff;outline-offset:2px}
.mew-tr svg{display:block;width:100%;height:100%;fill:currentColor;pointer-events:none}
.mew-tr[data-state=busy]{pointer-events:none;background:#0866ff}
.mew-tr[data-state=busy] svg{animation:mew-tr-spin .8s linear infinite;fill:none;stroke:currentColor;stroke-width:2.5;stroke-linecap:round}
.mew-tr[data-state=undo]{background:#0866ff}
.mew-tr[data-state=undo]:hover{background:#0a52cc}
.mew-tr[data-state=error]{background:#d93025}
@keyframes mew-tr-in{from{opacity:0;transform:scale(.7)}to{opacity:1;transform:scale(1)}}
@keyframes mew-tr-spin{to{transform:rotate(360deg)}}
html[data-mew-motion=reduce] .mew-tr{animation:none;transition:none}
html[data-mew-motion=reduce] .mew-tr:hover,html[data-mew-motion=reduce] .mew-tr:active{transform:none}
html[data-mew-motion=reduce] .mew-tr[data-state=busy] svg{animation-duration:1.6s}
`;
const TR_TEXT = {
  en: { translate: 'Translate message', original: 'Show original', selection: 'Translate selection', busy: 'Translating' },
  vi: { translate: 'Dịch tin nhắn', original: 'Hiện bản gốc', selection: 'Dịch đoạn đã chọn', busy: 'Đang dịch' },
};
const trText = () => TR_TEXT[(document.documentElement?.lang || navigator.language || 'en').toLowerCase().startsWith('vi') ? 'vi' : 'en'];
const trLetter = /\p{L}/u;
// message row -> [{ node, original, translated }]
const trDone = new Map();
let trButtonEl = null;
let trMenuRow = null;
let trMenuWatch = null;
let trMenuTimer = 0;
let trTarget = null;
let trBusy = false;
// Whether the mouse button is held while selecting: the button waits for the
// release.
let trDragging = false;
let trTimer = 0;

const trEnabled = () => mewPrefs.get('translate') === true && mewPrefs.get('redactMode') !== true;
const trRowOf = (node) => {
  const el = node instanceof Element ? node : node?.parentElement;
  return el?.closest?.(TR_ROW) ?? null;
};
// Text Messenger keeps for screen readers only (the sender's name, say): drawn
// in a box of a pixel or two, so nothing the reader sees.
function trHidden(el, row) {
  for (let e = el; e && e !== row; e = e.parentElement) {
    if (e.getClientRects().length === 0) continue;
    const rect = e.getBoundingClientRect();
    if (rect.width <= 2 || rect.height <= 2) return true;
  }
  return false;
}
// The text nodes of a message that hold what was written in it.
function trNodes(row) {
  const nodes = [];
  const walker = document.createTreeWalker(row, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const el = node.parentElement;
    if (!el || !trLetter.test(node.data)) continue;
    const skipped = el.closest(TR_SKIP);
    if (skipped && row.contains(skipped)) continue;
    const block = el.closest('[dir="auto"]');
    if (!block || !row.contains(block)) continue;
    if (trHidden(el, row)) continue;
    nodes.push(node);
  }
  return nodes;
}
// What of each node is to be translated: all of it, or the selected part.
function trWholeItems(row) {
  return trNodes(row).map((node) => ({ node, start: 0, end: node.data.length, data: node.data }));
}
function trSelectionItems(range, row) {
  const items = [];
  for (const node of trNodes(row)) {
    if (!range.intersectsNode(node)) continue;
    const start = node === range.startContainer ? range.startOffset : 0;
    const end = node === range.endContainer ? range.endOffset : node.data.length;
    if (end > start && trLetter.test(node.data.slice(start, end))) items.push({ node, start, end, data: node.data });
  }
  return items;
}
function trCurrentSelection() {
  const selection = window.getSelection?.();
  if (!selection || selection.isCollapsed || selection.rangeCount === 0) return null;
  const range = selection.getRangeAt(0);
  const row = trRowOf(range.startContainer);
  if (!row || row !== trRowOf(range.endContainer) || editing(range.commonAncestorContainer instanceof Element ? range.commonAncestorContainer : range.commonAncestorContainer.parentElement)) return null;
  const items = trSelectionItems(range, row);
  return items.length ? { kind: 'selection', row, range: range.cloneRange() } : null;
}
const trActive = (row) => (trDone.get(row) ?? []).filter((entry) => entry.node.isConnected && entry.node.data === entry.translated);

function trRestore(row) {
  for (const entry of trActive(row)) entry.node.data = entry.original;
  trDone.delete(row);
}
function trRestoreAll() {
  for (const row of [...trDone.keys()]) trRestore(row);
}

function trEnsureButton() {
  if (trButtonEl) return trButtonEl;
  const style = document.createElement('style');
  style.textContent = TR_CSS;
  (document.head ?? document.documentElement ?? document).append(style);
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'mew-tr';
  button.setAttribute('data-mew-translate', '');
  // The selection stays while the button is pressed.
  button.addEventListener('mousedown', (event) => event.preventDefault());
  button.addEventListener('click', (event) => {
    event.preventDefault();
    event.stopPropagation();
    trPress();
  });
  (document.documentElement ?? document).append(button);
  trButtonEl = button;
  return button;
}
// The picture on the button: an icon, or the spinner while a translation is on its way.
function trSetIcon(button, name, title) {
  const NS = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(NS, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  if (name === 'busy') {
    const circle = document.createElementNS(NS, 'circle');
    for (const [key, value] of [['cx', '12'], ['cy', '12'], ['r', '8'], ['stroke-dasharray', '38 14']]) circle.setAttribute(key, value);
    svg.append(circle);
  } else {
    const path = document.createElementNS(NS, 'path');
    path.setAttribute('d', TR_ICONS[name]);
    svg.append(path);
  }
  button.replaceChildren(svg);
  button.setAttribute('data-state', name);
  button.title = title;
  button.setAttribute('aria-label', title);
}
function trShow(icon, title, left, top) {
  const button = trEnsureButton();
  if (button.getAttribute('data-state') !== icon || button.title !== title) trSetIcon(button, icon, title);
  button.style.left = `${clamp(left, 0, window.innerWidth - TR_SIZE)}px`;
  button.style.top = `${clamp(top, 0, window.innerHeight - TR_SIZE)}px`;
  button.style.display = 'block';
}
function trHide() {
  if (trButtonEl) trButtonEl.style.display = 'none';
  trTarget = null;
}
// The box of a message's text, as the page draws it.
const trTextRect = (row) => {
  const safe = (rect) => rect && (rect.width > 0 || rect.height > 0) ? rect : null;
  let rect = null;
  for (const node of trNodes(row)) {
    const range = document.createRange();
    range.selectNodeContents(node);
    const part = safe(range.getBoundingClientRect?.());
    if (!part) continue;
    rect = rect
      ? { left: Math.min(rect.left, part.left), top: Math.min(rect.top, part.top), right: Math.max(rect.right, part.right), bottom: Math.max(rect.bottom, part.bottom) }
      : { left: part.left, top: part.top, right: part.right, bottom: part.bottom };
  }
  return rect ?? row.getBoundingClientRect();
};
// The message bubble: the closest ancestor of the text that is drawn with
// rounded corners and no wider than the text plus its padding; the text's box
// grown by a bubble's padding when there is none.
function trBubbleRect(row) {
  const text = trTextRect(row);
  const first = trNodes(row)[0];
  for (let el = first?.parentElement, i = 0; el && i < 10; el = el.parentElement, i++) {
    const rect = el.getBoundingClientRect();
    if (rect.width === 0) continue;
    if (rect.width > text.right - text.left + 60 || rect.height > text.bottom - text.top + 40) break;
    if ((parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0) >= 8) return rect;
  }
  return { left: text.left - 12, right: text.right + 12, top: text.top - 8, bottom: text.bottom + 8 };
}
// Messages of the user sit on the right of the chat, the others on the left
// beside their avatar.
function trIsOwn(row, bubble) {
  const main = row.closest('[role="main"]')?.getBoundingClientRect();
  return !!main && (bubble.left + bubble.right) / 2 > (main.left + main.right) / 2;
}

// Where the button goes: just after the end of a selection; for a whole
// message on the bottom corner of the bubble that is away from the avatar (the
// left one for the user's own messages, the right one for the others).
function trPlace(target) {
  if (target.kind === 'selection') {
    const rects = [...(target.range.getClientRects?.() ?? [])].filter((rect) => rect.width > 0 || rect.height > 0);
    const last = rects.at(-1);
    // Scrolled out of sight: nothing to point at.
    if (last && (last.bottom < 0 || last.top > window.innerHeight)) return null;
    if (last) return { left: last.right + 4, top: last.bottom + 2 };
  }
  const bubble = trBubbleRect(target.row);
  const x = trIsOwn(target.row, bubble) ? bubble.left + 4 : bubble.right - 4;
  return { left: x - TR_SIZE / 2, top: bubble.bottom - 2 - TR_SIZE / 2 };
}

// Decides what the button offers now: translating the selection, if any.
function trRefresh() {
  if (trBusy) return;
  if (trDragging) {
    trHide();
    return;
  }
  for (const row of [...trDone.keys()]) if (!row.isConnected) trDone.delete(row);
  const target = trEnabled() ? trCurrentSelection() : null;
  if (!target) {
    trHide();
    return;
  }
  const at = trPlace(target);
  if (!at) {
    trHide();
    return;
  }
  trTarget = target;
  trShow('translate', trText().selection, at.left, at.top);
}

async function trTranslate(items) {
  const invoke = window.__TAURI_INTERNALS__?.invoke;
  if (typeof invoke !== 'function') throw new Error('translation unavailable');
  const texts = items.map((item) => item.data.slice(item.start, item.end).trim());
  const out = await invoke('translate_text', { texts });
  if (!Array.isArray(out) || out.length !== items.length || out.some((text) => typeof text !== 'string')) {
    throw new Error('unexpected answer');
  }
  return out;
}
function trApply(row, items, out) {
  const entries = trDone.get(row) ?? [];
  items.forEach((item, index) => {
    const { node } = item;
    // The page changed this text while the answer was on its way.
    if (!node.isConnected || node.data !== item.data) return;
    const slice = item.data.slice(item.start, item.end);
    const lead = slice.match(/^\s*/)[0];
    const trail = slice.match(/\s*$/)[0];
    const next = item.data.slice(0, item.start) + lead + out[index].trim() + trail + item.data.slice(item.end);
    let entry = entries.find((known) => known.node === node);
    if (!entry) {
      entry = { node, original: node.data, translated: next };
      entries.push(entry);
    }
    entry.translated = next;
    node.data = next;
  });
  if (entries.length) trDone.set(row, entries);
}
// Translates a selection, or a whole message (target.kind 'row').
async function trPress(target = trTarget) {
  if (trBusy || !target) return;
  const items = target.kind === 'selection' ? trSelectionItems(target.range, target.row) : trWholeItems(target.row);
  if (!items.length) return;
  trBusy = true;
  trTarget = target;
  const at = trPlace(target) ?? { left: 0, top: 0 };
  trShow('busy', trText().busy, at.left, at.top);
  const button = trEnsureButton();
  let failure = null;
  try {
    trApply(target.row, items, await trTranslate(items));
  } catch (error) {
    failure = typeof error === 'string' ? error : error?.message || 'translation failed';
    // A refusal from the app is logged there; this is the page's own failing.
    if (typeof error !== 'string') pageFailed('translate', error);
  }
  trBusy = false;
  if (failure) {
    trSetIcon(button, 'error', failure);
    trBusy = true;
    trTarget = null;
    setTimeout(() => { trBusy = false; trRefresh(); }, 2500);
    return;
  }
  trRefresh();
}

document.addEventListener('mousedown', (event) => {
  if (event.button !== 0 || (trButtonEl && trButtonEl.contains(event.target))) return;
  trDragging = true;
  if (!trBusy) trHide();
}, { capture: true, passive: true });
// The mouse is let go: with a mouseup, or, when the press started a drag of
// already selected text, with the end of that drag (no mouseup follows then).
const trRelease = () => {
  if (!trDragging) return;
  trDragging = false;
  clearTimeout(trTimer);
  trTimer = setTimeout(trRefresh, 30);
};
for (const type of ['mouseup', 'dragend', 'pointercancel']) {
  document.addEventListener(type, trRelease, { capture: true, passive: true });
}
window.addEventListener('blur', trRelease, { passive: true });
document.addEventListener('mousemove', (event) => { if (trDragging && event.buttons === 0) trRelease(); }, { capture: true, passive: true });
document.addEventListener('selectionchange', () => {
  clearTimeout(trTimer);
  trTimer = setTimeout(trRefresh, 120);
}, { passive: true });
// The message whose "..." button this is: the one message inside the closest
// ancestor that holds exactly one.
function trRowOfToolbarButton(button) {
  for (let el = button.parentElement; el && !el.matches('[role="main"], [role="log"]'); el = el.parentElement) {
    if (el.matches('[data-message-id]')) return el;
    const rows = el.querySelectorAll('[data-message-id]');
    if (rows.length === 1) return rows[0];
    if (rows.length > 1) return null;
  }
  return null;
}
function trUnwatchMenu() {
  trMenuWatch?.disconnect();
  trMenuWatch = null;
  clearTimeout(trMenuTimer);
}
function trMenuIcon(name, like) {
  const NS = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(NS, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  const path = document.createElementNS(NS, 'path');
  path.setAttribute('d', TR_ICONS[name]);
  svg.append(path);
  const rect = like?.getBoundingClientRect?.();
  const size = rect && rect.width > 0 ? rect.width : 20;
  svg.style.cssText = `width:${size}px;height:${size}px;flex:none;fill:currentColor`;
  return svg;
}
function trCloseMenu() {
  document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', keyCode: 27, which: 27, bubbles: true, cancelable: true }));
}
// A copy of the menu's first item (so it looks like the others) that translates
// the message, or shows its original text once it has been translated.
function trAddMenuItem(menu, row) {
  const model = menu.querySelector('[role="menuitem"]');
  const item = model.cloneNode(true);
  for (const attribute of ['id', 'aria-label', 'aria-describedby', 'aria-controls', 'aria-haspopup', 'aria-expanded']) item.removeAttribute(attribute);
  item.setAttribute('data-mew-tr-item', '');
  const restoring = trActive(row).length > 0;
  const label = restoring ? trText().original : trText().translate;
  let placed = false;
  const walker = document.createTreeWalker(item, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    if (!node.data.trim()) continue;
    node.data = placed ? '' : label;
    placed = true;
  }
  if (!placed) item.append(label);
  const icon = item.querySelector('svg, i');
  const modelIcon = model.querySelector('svg, i');
  icon?.replaceWith(trMenuIcon(restoring ? 'undo' : 'translate', modelIcon));
  // Messenger lights an item up from script (its highlight layer gets
  // `inset: 0` and turns opaque on hover), which a copy does not have.
  const layer = item.querySelector('[data-visualcompletion="ignore"]');
  if (layer) {
    const colour = (getComputedStyle(item.querySelector('span') ?? item).color.match(/\d+/g) ?? [255, 255, 255]).slice(0, 3).join(',');
    const light = () => { layer.style.cssText = `inset:0px;opacity:1;background-color:rgba(${colour},.1)`; };
    const dim = () => layer.removeAttribute('style');
    item.addEventListener('mouseenter', light);
    item.addEventListener('mouseleave', dim);
    item.addEventListener('focus', light);
    item.addEventListener('blur', dim);
  }
  const act = (event) => {
    event.preventDefault();
    event.stopPropagation();
    trCloseMenu();
    if (restoring) trRestore(row);
    else trPress({ kind: 'row', row });
  };
  item.addEventListener('click', act, true);
  item.addEventListener('keydown', (event) => { if (event.key === 'Enter' || event.key === ' ') act(event); }, true);
  model.before(item);
}
// After a message's "..." button is pressed, waits for its menu to appear.
function trWatchMenu(row) {
  trUnwatchMenu();
  trMenuRow = row;
  const inject = () => {
    const menu = [...document.querySelectorAll('[role="menu"]')]
      .find((m) => visible(m) && m.querySelector('[role="menuitem"]') && !m.querySelector('[data-mew-tr-item]'));
    if (!menu || !trMenuRow?.isConnected) return;
    trUnwatchMenu();
    trAddMenuItem(menu, trMenuRow);
  };
  trMenuWatch = new MutationObserver(inject);
  trMenuWatch.observe(document.body ?? document.documentElement, { childList: true, subtree: true });
  trMenuTimer = setTimeout(trUnwatchMenu, 4000);
  inject();
}
document.addEventListener('click', (event) => {
  if (!trEnabled() || !(event.target instanceof Element)) return;
  const toolbar = event.target.closest('[role="toolbar"]');
  const button = event.target.closest('[role="button"]');
  if (!toolbar || !button || !toolbar.contains(button)) return;
  const buttons = [...toolbar.querySelectorAll('[role="button"]')];
  const more = button.getAttribute('aria-haspopup') === 'menu' || (buttons.length >= 3 && button === buttons.at(-1));
  const row = more ? trRowOfToolbarButton(button) : null;
  if (row && trNodes(row).length) trWatchMenu(row);
}, { capture: true, passive: true });
document.addEventListener('scroll', () => trRefresh(), { capture: true, passive: true });
mewPrefs.onChange(() => {
  if (!trEnabled()) trRestoreAll();
  trRefresh();
});
