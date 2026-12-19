// What the agent bridge (57-mcp.js) can do to one chat or one message by
// pressing the same buttons and menu entries the user would. Every action
// fails with a short reason ("not_found", "thread_not_found", ...) when
// Messenger's page is not the way this expects, and leaves nothing half-open:
// a menu or dialog it opened is closed again.
const MCP_FILE_MAX = 8 * 1024 * 1024;

// Menu entries by action, in English and Vietnamese. Anchored so that "Mute"
// never matches "Unmute".
const mcpMenuItem = {
  mark_read: /^(mark as read|đánh dấu là đã đọc|đánh dấu đã đọc)/i,
  mark_unread: /^(mark as unread|đánh dấu là chưa đọc|đánh dấu chưa đọc)/i,
  mute: /^(mute( notifications| chat| conversation)?$|tắt thông báo)/i,
  unmute: /^(unmute|bật thông báo|bật lại thông báo)/i,
  archive: /^(archive|lưu trữ)/i,
  delete_chat: /^(delete( chat)?$|xóa|xoá)/i,
  unsend: /^(unsend|thu hồi)/i,
  reply: /^(reply|trả lời)/i,
  react: /^(react|bày tỏ cảm xúc|thả cảm xúc)/i,
};
const mcpNormalize = (el) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const mcpMenu = () => [...document.querySelectorAll('[role="menu"]')].find(visible) ?? null;
const mcpDialog = () => [...document.querySelectorAll('[role="dialog"]')].filter(visible).at(-1) ?? null;
const mcpPoint = (el, types) => {
  const rect = el.getBoundingClientRect();
  const init = { bubbles: true, cancelable: true, view: window,
    clientX: rect.left + rect.width / 2, clientY: rect.top + rect.height / 2 };
  for (const type of types) {
    el.dispatchEvent(type.startsWith('pointer') ? new PointerEvent(type, { ...init, pointerType: 'mouse' })
      : new MouseEvent(type, init));
  }
};
const mcpHover = (el) => mcpPoint(el, ['pointerover', 'pointerenter', 'mouseover', 'mouseenter', 'pointermove', 'mousemove']);
const mcpLabelOf = (el) => (el.getAttribute('aria-label') || mcpNormalize(el)).trim();
// A menu entry says its name as text or as a label, depending on the menu.
const mcpNameMatches = (el, re) => re.test(mcpNormalize(el)) || re.test(el.getAttribute('aria-label') ?? '');
// Dialogs draw a second, disabled copy of their buttons.
const mcpUsable = (el) => visible(el) && el.getAttribute('aria-disabled') !== 'true';

async function mcpPressIn(scope, re, ms = 2000) {
  const found = await until(() => [...scope().querySelectorAll('[role="button"],[role="menuitem"],[role="radio"],button')]
    .find((el) => mcpUsable(el) && re.test(mcpLabelOf(el))), ms);
  if (!found) throw new Error('not_found');
  found.click();
  return found;
}
async function mcpOpenThread(thread) {
  if (!validId(thread)) throw new Error('invalid_thread');
  if (threadFrom(location.href) === thread) return;
  const link = await until(() => [...document.querySelectorAll('a[href*="/t/"]')]
    .find((a) => threadFrom(a.href) === thread), 3000);
  if (!link) throw new Error('thread_not_found');
  link.click();
  if (!await until(() => threadFrom(location.href) === thread, 3000)) throw new Error('thread_not_found');
}
const mcpCloseMenus = () => { if (ctxMenuOpen()) ctxDismiss(); };

// ---- chats (the row in the list) --------------------------------------------

async function mcpChatRow(thread) {
  if (!validId(thread)) throw new Error('invalid_thread');
  const link = await until(() => [...document.querySelectorAll('[role="row"] a[href*="/t/"]')]
    .find((a) => threadFrom(a.href) === thread), 3000);
  const row = link?.closest('[role="row"]');
  if (!row) throw new Error('thread_not_found');
  return row;
}
async function mcpChatMenu(thread, wanted) {
  mcpCloseMenus();
  const row = await mcpChatRow(thread);
  row.scrollIntoView?.({ block: 'nearest' });
  mcpHover(row);
  const button = await until(() => ctxThreadButton(row), 1500);
  if (!button) throw new Error('not_found');
  ctxPress(button);
  const menu = await until(mcpMenu, 2000);
  if (!menu) throw new Error('menu_not_found');
  const item = [...menu.querySelectorAll('[role="menuitem"]')]
    .find((el) => visible(el) && wanted.some((re) => mcpNameMatches(el, re)));
  if (!item) {
    mcpCloseMenus();
    throw new Error('not_found');
  }
  item.click();
}
// Muting asks what to mute, then for how long. This answers "messages and
// calls" and "until I turn it back on", whichever steps Messenger shows, and
// closes the dialog if a step is not one it knows.
const MUTE_ALL = /(messages and calls|tin nhắn và cuộc gọi)/i;
const MUTE_FOREVER = /until i turn it back on|until you turn it back on|đến khi tôi bật lại|đến khi bạn bật lại/i;
const MUTE_NEXT = /^(next|tiếp|mute|tắt thông báo|save|lưu|done|xong|ok)$/i;
const dialogButtons = (dialog) => [...dialog.querySelectorAll('[role="button"],button')]
  .filter((el) => visible(el) && el.getAttribute('aria-disabled') !== 'true' && mcpLabelOf(el));
async function mcpMuteForever() {
  try {
    for (let step = 0; step < 4; step += 1) {
      // A dialog is there before its content is.
      const dialog = await until(() => { const d = mcpDialog(); return d && dialogButtons(d).length ? d : null; },
        step ? 1500 : 2500);
      if (!dialog) return;
      const choices = [...dialog.querySelectorAll('label,[role="radio"],[role="menuitemradio"],[role="option"]')];
      (choices.find((el) => MUTE_FOREVER.test(mcpNormalize(el))) ??
        choices.find((el) => MUTE_ALL.test(mcpNormalize(el))))?.click();
      await pause(150);
      // Picking an answer can redraw the dialog, so look at it again.
      const current = mcpDialog() ?? dialog;
      const button = dialogButtons(current).find((el) => MUTE_NEXT.test(mcpLabelOf(el)));
      if (!button) throw new Error('not_found');
      const before = mcpNormalize(current);
      button.click();
      // The old step stays on screen until the next one has loaded.
      await until(() => { const d = mcpDialog(); return !d || mcpNormalize(d) !== before; }, 2500);
    }
    if (mcpDialog()) throw new Error('not_found');
  } catch (error) {
    if (mcpDialog()) ctxDismiss();
    throw error;
  }
}
// Deleting asks again.
async function mcpConfirm(re) {
  const dialog = await until(mcpDialog, 2000);
  if (!dialog) throw new Error('not_found');
  await mcpPressIn(() => mcpDialog() ?? document, re, 1500);
}

const mcpChatOps = {
  mark_read: () => [mcpMenuItem.mark_read],
  mark_unread: () => [mcpMenuItem.mark_unread],
  archive: () => [mcpMenuItem.archive],
  mute: ({ muted }) => [muted === false ? mcpMenuItem.unmute : mcpMenuItem.mute],
  delete_chat: () => [mcpMenuItem.delete_chat],
};

// ---- messages ---------------------------------------------------------------

async function mcpMessageRow(thread, message) {
  if (!validId(message)) throw new Error('invalid_message');
  await mcpOpenThread(thread);
  const row = await until(() => document.querySelector(`[role="main"] [data-message-id="${CSS.escape(message)}"]`), 3000);
  if (!row) throw new Error('message_not_found');
  row.scrollIntoView?.({ block: 'center' });
  mcpHover(row);
  return row;
}
const mcpToolbarButton = (row, re) => [...row.querySelectorAll('[role="toolbar"] [role="button"]')]
  .find((el) => re.test(el.getAttribute('aria-label') ?? ''));

// Messenger's quick reactions, in the order it shows them.
const mcpReactions = ['👍', '❤️', '😆', '😮', '😢', '😠'];
const mcpEmojiOf = (el) => (el.querySelector('img[alt]')?.alt || mcpNormalize(el) || el.getAttribute('aria-label') || '')
  .replace(/\uFE0F/g, '');

const mcpMessageOps = {
  async reply({ thread, message, text, nonce }) {
    const row = await mcpMessageRow(thread, message);
    const button = await until(() => mcpToolbarButton(row, mcpMenuItem.reply), 1500);
    if (!button) throw new Error('not_found');
    button.click();
    const outcome = new Promise((resolve) => replyWaiters.set(nonce, resolve));
    if (!queueReply({ thread, text, nonce })) {
      replyWaiters.delete(nonce);
      throw new Error('invalid_text');
    }
    const { ok, reason } = await outcome;
    if (!ok) throw new Error(reason || 'send_failed');
    return { sent: true };
  },
  async react({ thread, message, emoji }) {
    const position = mcpReactions.indexOf(emoji);
    if (position < 0) throw new Error('unknown_reaction');
    const row = await mcpMessageRow(thread, message);
    const button = await until(() => mcpToolbarButton(row, mcpMenuItem.react), 1500);
    if (!button) throw new Error('not_found');
    button.click();
    const picked = await until(() => {
      const menu = mcpMenu();
      const options = menu ? [...menu.querySelectorAll('[role="menuitemradio"]')].filter(visible) : [];
      return options.length ? options : null;
    }, 2000);
    const wanted = emoji.replace(/\uFE0F/g, '');
    const choice = picked && (picked.find((el) => mcpEmojiOf(el) === wanted) ?? picked[position]);
    if (!choice) {
      mcpCloseMenus();
      throw new Error('not_found');
    }
    choice.click();
    return { reacted: true };
  },
  async unsend({ thread, message }) {
    const row = await mcpMessageRow(thread, message);
    // The last button of the toolbar, whose label says "more actions".
    const more = await until(() => mcpToolbarButton(row, /^(more|hành động khác|thêm)/i), 1500);
    if (!more) throw new Error('not_found');
    ctxPress(more);
    const menu = await until(mcpMenu, 2000);
    const item = menu && [...menu.querySelectorAll('[role="menuitem"]')]
      .find((el) => visible(el) && mcpNameMatches(el, mcpMenuItem.unsend));
    if (!item) {
      mcpCloseMenus();
      throw new Error('not_found');
    }
    item.click();
    const dialog = await until(mcpDialog, 2000);
    if (!dialog) throw new Error('not_found');
    // "Unsend for everyone" is the one that takes the message back for the others.
    [...dialog.querySelectorAll('[role="radio"],label')]
      .find((el) => /unsend for everyone|thu hồi với mọi người/i.test(mcpNormalize(el)))?.click();
    await pause(150);
    await mcpPressIn(() => mcpDialog() ?? document, /^(remove|unsend|gỡ|thu hồi)$/i, 1500);
    return { unsent: true };
  },
};

// ---- files ------------------------------------------------------------------

async function mcpSendFile({ thread, name, mime, data, caption }) {
  if (typeof data !== 'string' || data.length === 0 || data.length > Math.ceil(MCP_FILE_MAX * 4 / 3) + 8) throw new Error('invalid_file');
  if (typeof name !== 'string' || name.length === 0 || name.length > 200 || /[\\/\x00-\x1f]/.test(name)) throw new Error('invalid_file');
  if (typeof mime !== 'string' || !/^[a-z]+\/[a-z0-9.+-]+$/i.test(mime)) throw new Error('invalid_file');
  await mcpOpenThread(thread);
  const field = await until(composer, 3000);
  if (!field) throw new Error('composer_not_found');
  const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
  const transfer = new DataTransfer();
  transfer.items.add(new File([bytes], name, { type: mime }));
  // Old rows leave the page as new ones arrive, so a new id says it was sent.
  const messageIds = () => new Set([...document.querySelectorAll('[role="main"] [data-message-id]')]
    .map((el) => el.getAttribute('data-message-id')));
  const before = messageIds();
  // The page has a file input for its attach button; handing it the file is
  // what choosing one in the file dialog does.
  const input = [...document.querySelectorAll('[role="main"] input[type="file"]')].at(-1)
    ?? [...document.querySelectorAll('input[type="file"]')].at(-1);
  if (!input) throw new Error('attach_failed');
  input.files = transfer.files;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  input.dispatchEvent(new Event('change', { bubbles: true }));
  await pause(1500);
  field.focus();
  if (typeof caption === 'string' && caption) replaceText(field, caption);
  pressEnter(field);
  if (!await until(() => [...messageIds()].some((id) => !before.has(id)), 15000)) throw new Error('send_failed');
  return { sent: true };
}

Object.assign(mcpOps, {
  async chat_action({ thread, name, muted }) {
    if (!Object.hasOwn(mcpChatOps, name)) throw new Error('unknown_action');
    await mcpChatMenu(thread, mcpChatOps[name]({ muted }));
    if (name === 'mute' && muted !== false) await mcpMuteForever();
    if (name === 'delete_chat') await mcpConfirm(/^(delete( chat)?|xóa( đoạn chat)?|xoá( đoạn chat)?)$/i);
    return { done: true };
  },
  async message_action({ name, ...rest }) {
    if (!Object.hasOwn(mcpMessageOps, name)) throw new Error('unknown_action');
    return mcpMessageOps[name](rest);
  },
  async send_file(request) {
    return mcpSendFile(request);
  },
  async zoom({ mode }) {
    const action = { in: 'zoom-in', out: 'zoom-out', reset: 'zoom-reset' }[mode];
    if (!action) throw new Error('unknown_action');
    if (!window.__mewDesktopAction(action)) throw new Error('not_found');
    return { done: true };
  },
});
