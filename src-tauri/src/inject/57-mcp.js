// The agent bridge. The app (mcp.rs) asks for something by evaluating
// window.__mewMcp({ id, op, ... }) in the account's page, and the answer goes
// back as one mcp_result event with the same id. Nothing here runs unless the
// app asks, and the app asks only for what the user allowed in Settings.
const MCP_MAX_CHATS = 100;
const MCP_MAX_MESSAGES = 50;
const mcpCount = (value, fallback, max) =>
  (Number.isInteger(value) && value > 0 ? Math.min(value, max) : fallback);
const mcpReport = (id, ok, payload) =>
  send(ok ? { kind: 'mcp_result', id, ok: true, data: payload ?? null }
    : { kind: 'mcp_result', id, ok: false, reason: String(payload || 'error').slice(0, 40) });

const mcpOps = {
  async chats({ limit }) {
    return fbData.chats(mcpCount(limit, 30, MCP_MAX_CHATS));
  },
  async search_chats({ query, limit }) {
    if (typeof query !== 'string' || query.length === 0 || query.length > 200) throw new Error('invalid_query');
    const needle = query.toLowerCase();
    const found = (await fbData.chats(MCP_MAX_CHATS * 5))
      .filter((chat) => chat.title.toLowerCase().includes(needle));
    return found.slice(0, mcpCount(limit, 20, MCP_MAX_CHATS));
  },
  async messages({ thread, limit }) {
    if (!validId(thread)) throw new Error('invalid_thread');
    return fbData.messages(thread, mcpCount(limit, 20, MCP_MAX_MESSAGES));
  },
  async send({ thread, text, nonce }) {
    if (!validId(thread) || !validId(nonce)) throw new Error('invalid_thread');
    const outcome = new Promise((resolve) => replyWaiters.set(nonce, resolve));
    if (!queueReply({ thread, text, nonce })) {
      replyWaiters.delete(nonce);
      throw new Error('invalid_text');
    }
    const { ok, reason } = await outcome;
    if (!ok) throw new Error(reason || 'send_failed');
    return { sent: true };
  },
  async status() {
    return { thread: threadFrom(location.href), signed_in: !/\/(login|checkpoint)/.test(location.pathname) };
  },
  async action({ name }) {
    if (!['new-chat', 'next-chat', 'prev-chat', 'logout'].includes(name)) throw new Error('unknown_action');
    if (!window.__mewDesktopAction(name)) throw new Error('not_found');
    return { done: true };
  },
  async search({ query }) {
    if (typeof query !== 'string' || query.length > 200) throw new Error('invalid_query');
    if (!window.__mewDesktopAction('search')) throw new Error('not_found');
    const field = document.activeElement;
    if (!(field instanceof HTMLInputElement)) throw new Error('not_found');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(field, query);
    field.dispatchEvent(new Event('input', { bubbles: true }));
    return { done: true };
  },
};

window.__mewMcp = (request) => {
  const { id, op } = request ?? {};
  if (!Number.isSafeInteger(id) || id <= 0 || typeof op !== 'string' || !Object.hasOwn(mcpOps, op)) return false;
  mcpOps[op](request).then(
    (data) => mcpReport(id, true, data),
    (error) => mcpReport(id, false, error?.message || 'error'),
  );
  return true;
};
