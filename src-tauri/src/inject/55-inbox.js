// What the chat heads list: the unread chats with name,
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

const httpsUrl = (value) => (typeof value === 'string' && value.startsWith('https://') ? value : null);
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
    picture: httpsUrl(row.querySelector('img')?.src)
      ?? httpsUrl(row.querySelector('svg image')?.getAttribute('href') ?? row.querySelector('svg image')?.getAttribute('xlink:href')),
    at: 0,
    group: false,
  };
};

const RECENT_MAX = 15;

// The views are local pages, not Messenger's: a picture's address does not
// reliably load there. The page itself can fetch it, so the picture is sent
// drawn small, as a JPEG. Each address is drawn once.
const PICTURE_SIDE = 96;
const PICTURE_RETRY_MS = 5 * 60 * 1000;
const drawnPictures = new Map();
const drawPicture = async (url) => {
  const response = await fetch(url, { credentials: 'omit' });
  if (!response.ok) return null;
  const bitmap = await createImageBitmap(await response.blob());
  const side = Math.min(bitmap.width, bitmap.height);
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = PICTURE_SIDE;
  canvas.getContext('2d').drawImage(bitmap, (bitmap.width - side) / 2, (bitmap.height - side) / 2, side, side, 0, 0, PICTURE_SIDE, PICTURE_SIDE);
  return canvas.toDataURL('image/jpeg', 0.82);
};
// The drawn picture, or the address itself where it cannot be drawn.
const inlinePicture = async (url) => {
  if (!httpsUrl(url)) return null;
  const known = drawnPictures.get(url);
  if (known && (known.data || Date.now() < known.retryAt)) return known.data ?? url;
  let data = null;
  try { data = await drawPicture(url); } catch { data = null; }
  drawnPictures.set(url, { data, retryAt: Date.now() + PICTURE_RETRY_MS });
  return data ?? url;
};
// The last picture drawn for each chat: Messenger's addresses expire and some
// chats have none for a while, and a chat head should not fall back to a
// letter once its picture has been seen.
const THREAD_PICTURES_MAX = 200;
const threadPictures = new Map();
const withPictures = (items) => Promise.all(items.map(async (item) => {
  let picture = await inlinePicture(item.picture);
  if (typeof picture === 'string' && picture.startsWith('data:')) {
    threadPictures.delete(item.thread);
    threadPictures.set(item.thread, picture);
    if (threadPictures.size > THREAD_PICTURES_MAX) threadPictures.delete(threadPictures.keys().next().value);
  } else if (threadPictures.has(item.thread)) {
    picture = threadPictures.get(item.thread);
  }
  const sender = item.sender ? { ...item.sender, picture: await inlinePicture(item.sender.picture) } : null;
  return { ...item, picture, sender };
}));

// The newest chats, read or not; empty where the database does not answer.
const recentItems = async () => {
  try {
    return (await fbData.recentSummaries(RECENT_MAX))
      .filter((item) => validId(item.thread))
      .map((item) => ({
        thread: String(item.thread),
        title: clip(item.title, 140),
        snippet: cipher(item.snippet) ? '' : clip(item.snippet, 300),
        picture: httpsUrl(item.picture) ?? httpsUrl(rowSummary(String(item.thread)).picture),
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
      unread_count: Number.isInteger(base.unread_count) && base.unread_count >= 0 ? base.unread_count : null,
      sender: base.sender && typeof base.sender.name === 'string' && base.sender.name.trim()
        ? { name: clip(base.sender.name, 140), picture: httpsUrl(base.sender.picture) }
        : null,
    };
  });
};

async function sendInbox(threads) {
  if (inboxChecking) return;
  inboxChecking = true;
  try {
    const items = await withPictures(threads.length > 0 ? await inboxItems(threads) : []);
    const recent = await withPictures(await recentItems());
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
  // Kept for days, and the picture's address expires sooner: save the picture
  // itself, drawn small (see 56-account-name.js).
  const picture = await inlinePicture(chat.picture);
  if (thread !== threadFrom(location.href)) return;
  activeReported = thread;
  send({
    kind: 'active_chat',
    thread,
    title: clip(chat.title, 140),
    picture,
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
  void sendInbox(threads).catch((error) => pageFailed('inbox', error));
}
