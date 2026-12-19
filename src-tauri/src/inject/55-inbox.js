// What the tray flyout and the chat heads list: the unread chats with name,
// last message and picture. Read from Messenger's database (see 32-fb-data),
// or from the rows of the chat list where it does not answer. Sent only when
// the list changed; syncUnread calls this on every change of the page, so it
// waits a little between reads.
const INBOX_EVERY_MS = 2000;
const INBOX_MAX = 20;
let inboxSignature = '';
let inboxNextAt = 0;
let inboxTimer = null;
let inboxChecking = false;

const httpsUrl = (value) => (typeof value === 'string' && value.startsWith('https://') && value.length <= 500 ? value : null);
// End-to-end encrypted chats can report their text as the raw payload
// ("2589625062##1170232642AQ...##..."); that is not something to show.
const cipher = (text) => /^\d{6,}##/.test(text) || /##\d{6,}$/.test(text);
const clip = (text, max) => String(text ?? '').replace(/[\x00-\x1f\x7f]+/g, ' ').trim().slice(0, max);

// The chat list row of a thread: its picture and its first two texts.
const rowSummary = (id) => {
  const link = [...document.querySelectorAll('a[href*="/t/"]')].find((a) => threadFrom(a.href) === id);
  const row = link?.closest('[role="row"],[role="listitem"],li');
  if (!row) return { thread: id, title: '', snippet: '', picture: null, at: 0, group: false };
  const texts = [...row.querySelectorAll('span,div')]
    .filter((el) => el.children.length === 0 && (el.textContent ?? '').trim())
    .map((el) => el.textContent.trim());
  return {
    thread: id,
    title: texts[0] ?? '',
    snippet: texts[1] ?? '',
    picture: httpsUrl(row.querySelector('img')?.src),
    at: 0,
    group: false,
  };
};

const RECENT_MAX = 15;

// The newest chats, read or not; empty where the database does not answer.
const recentItems = async () => {
  try {
    return (await fbData.recentSummaries(RECENT_MAX))
      .filter((item) => validId(item.thread))
      .map((item) => ({
        thread: String(item.thread),
        title: clip(item.title, 140),
        snippet: cipher(item.snippet) ? '' : clip(item.snippet, 300),
        picture: httpsUrl(item.picture),
        at: Number.isFinite(item.at) && item.at > 0 ? Math.floor(item.at) : 0,
        group: item.group === true,
        unread: item.unread === true,
      }));
  } catch { return []; }
};

const inboxItems = async (threads) => {
  let found = [];
  try { found = await fbData.unreadSummaries(INBOX_MAX); } catch { found = []; }
  const byThread = new Map(found.map((item) => [item.thread, item]));
  // The database is the better source; rows only fill what it did not give.
  const wanted = found.length > 0 ? found.map((item) => item.thread) : threads.slice(0, INBOX_MAX);
  return wanted.map((id) => {
    const base = byThread.get(id) ?? rowSummary(id);
    const row = base.title && base.picture ? null : rowSummary(id);
    return {
      thread: id,
      title: clip(base.title || row?.title, 140),
      snippet: cipher(base.snippet) ? '' : clip(base.snippet || row?.snippet, 300),
      picture: httpsUrl(base.picture) ?? httpsUrl(row?.picture),
      at: Number.isFinite(base.at) && base.at > 0 ? Math.floor(base.at) : 0,
      group: base.group === true,
      unread: true,
    };
  });
};

async function sendInbox(threads) {
  if (inboxChecking) return;
  inboxChecking = true;
  try {
    const items = threads.length > 0 ? await inboxItems(threads) : [];
    const recent = await recentItems();
    const signature = JSON.stringify([items, recent]);
    if (signature !== inboxSignature) {
      inboxSignature = signature;
      send({ kind: 'inbox', items, recent });
    }
  } finally {
    inboxChecking = false;
  }
}

// The chat open in this page, told to the app when it changes: the chat heads
// show it while the window is closed. Looked up again a little later where
// the database has not got it yet.
let activeReported = null;
let activeNextTry = 0;
async function reportActiveChat(thread) {
  if (!thread || !validId(thread) || thread === activeReported || Date.now() < activeNextTry) return;
  activeNextTry = Date.now() + 2000;
  let chat = null;
  try { chat = await fbData.chat(thread); } catch { chat = null; }
  if (!chat || thread !== threadFrom(location.href)) return;
  activeReported = thread;
  send({
    kind: 'active_chat',
    thread,
    title: clip(chat.title, 140),
    picture: httpsUrl(chat.picture),
    group: chat.group === true,
  });
}

function reportInbox(threads) {
  const wait = inboxNextAt - Date.now();
  if (wait > 0) {
    // A change inside the pause is read when it ends, not lost.
    if (!inboxTimer) {
      inboxTimer = setTimeout(() => { inboxTimer = null; reportInbox(unreadThreads()); }, wait);
    }
    return;
  }
  inboxNextAt = Date.now() + INBOX_EVERY_MS;
  void sendInbox(threads).catch(() => {});
}
