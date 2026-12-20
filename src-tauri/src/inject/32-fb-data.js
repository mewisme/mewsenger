// Messenger keeps conversations in a local database ("Lightspeed") that its
// own code reads through these modules. Reading it tells more than the DOM
// can: the list on screen is virtualized, and the DOM does not say whether a
// chat is muted. Lightspeed keeps 64-bit numbers as [high, low].
const fbData = (() => {
  const int64 = (value) => (Array.isArray(value)
    ? (BigInt(value[0]) << 32n) + BigInt(value[1] >>> 0)
    : BigInt(value ?? 0));
  const serverNow = () => {
    try { return fbModules.require('ServerTime').getMillis(); } catch { return Date.now(); }
  };
  // Messages that arrive this late are not news (a computer back from sleep
  // gets what it missed one by one).
  const LATE_MS = 2 * 60 * 1000;
  const database = async () => {
    await fbModules.load(['ReQL', 'LSDatabaseSingleton']);
    const ReQL = fbModules.require('ReQL');
    const db = await fbModules.require('LSDatabaseSingleton')?.LSDatabaseSingleton;
    if (typeof ReQL?.firstAsync !== 'function' || !db?.tables?.threads) throw new Error('database unavailable');
    return { ReQL, db };
  };
  const row = (ReQL, table, ...key) => ReQL.firstAsync(ReQL.fromTableAscending(table).getKeyRange(...key));
  const isMuted = (chat) => {
    const until = int64(chat.muteExpireTimeMs);
    return until === -1n || until > BigInt(Math.floor(serverNow()));
  };
  const picture = (name, source) => {
    try {
      const module = fbModules.require(name);
      return (typeof module === 'function' ? module : module?.default)?.(source) ?? null;
    } catch { return null; }
  };

  const idKey = (id) => [Number(BigInt(id) >> 32n), Number(BigInt(id) & 0xffffffffn)];

  const unreadChats = async () => {
    await fbModules.load(['MWPIsThreadUnread']);
    const isUnread = fbModules.require('MWPIsThreadUnread')?.isThreadUnreadForViewer;
    const { ReQL, db } = await database();
    if (typeof isUnread !== 'function' || typeof ReQL.toArrayAsync !== 'function') throw new Error('unread test unavailable');
    const all = await ReQL.toArrayAsync(ReQL.fromTableAscending(db.tables.threads));
    return { ReQL, db, chats: all.filter((chat) => isUnread(chat) && !isMuted(chat)) };
  };

  // The newest `limit` of `chats` as { thread, title, snippet, picture, at,
  // group, unread, unread_count, sender }. A one-to-one chat is keyed by the
  // other person's id, so that contact names and draws it.
  // The person a one-to-one chat is with. Most chats are keyed by that
  // person's id; an end-to-end encrypted one has a key of its own, and the
  // other person is found among its participants.
  const contactOf = async (ReQL, db, chat) => {
    const found = await row(ReQL, db.tables.contacts, chat.threadKey).catch(() => null);
    if (found) return found;
    try {
      const me = String(fbModules.require('CurrentUserInitialData')?.USER_ID ?? '');
      const members = await ReQL.toArrayAsync(
        ReQL.fromTableAscending(db.tables.participants).getKeyRange(idKey(String(int64(chat.threadKey)))));
      const other = members.find((member) => String(int64(member.contactId)) !== me);
      return other ? await row(ReQL, db.tables.contacts, other.contactId) : null;
    } catch { return null; }
  };
  const contactPicture = (contact) => picture('getLSMediaContactProfilePictureUrl', contact)
    ?? picture('getLSMediaContactProfilePictureLargeUrl', contact);

  // What an unread chat adds to its summary: how many messages from others
  // came after the read mark (null where the database holds none to count),
  // and, in a group, who sent the newest of them. Anything that cannot be
  // read gives null; the summary is still good without it.
  const NO_DETAIL = { unread_count: null, sender: null };
  const unreadDetail = async (ReQL, db, chat, group) => {
    const me = String(fbModules.require('CurrentUserInitialData')?.USER_ID ?? '');
    const thread = String(int64(chat.threadKey));
    let rows = null;
    try {
      if (db.tables.messages) {
        rows = await ReQL.toArrayAsync(ReQL.fromTableAscending(db.tables.messages).getKeyRange(idKey(thread)));
      }
    } catch { rows = null; }
    let count = null;
    let newest = null;
    if (Array.isArray(rows)) {
      const read = int64(chat.lastReadWatermarkTimestampMs);
      const fresh = rows.filter((m) => String(int64(m.senderId)) !== me && int64(m.timestampMs) > read);
      count = Math.max(1, fresh.length);
      for (const m of fresh) {
        if (!newest || int64(m.timestampMs) > int64(newest.timestampMs)) newest = m;
      }
    }
    let sender = null;
    if (group) {
      try {
        if (newest) {
          const contact = await row(ReQL, db.tables.contacts, newest.senderId).catch(() => null);
          const member = await row(ReQL, db.tables.participants, chat.threadKey, newest.senderId).catch(() => null);
          const name = String(member?.nickname || contact?.name || '');
          if (name) sender = { name, picture: contact ? contactPicture(contact) : null };
        } else if (typeof chat.snippet === 'string') {
          // Without messages the preview itself says who wrote: "Name: text".
          const members = await ReQL.toArrayAsync(
            ReQL.fromTableAscending(db.tables.participants).getKeyRange(idKey(thread)));
          for (const member of members) {
            const contact = await row(ReQL, db.tables.contacts, member.contactId).catch(() => null);
            const name = [member.nickname, contact?.name].find((n) => n && chat.snippet.startsWith(`${n}:`));
            if (name) {
              sender = { name: String(name), picture: contact ? contactPicture(contact) : null };
              break;
            }
          }
        }
      } catch { sender = null; }
    }
    return { unread_count: count, sender };
  };

  const summarize = async (ReQL, db, chats, limit, isUnread) => {
    await fbModules.load(['getLSMediaContactProfilePictureUrl', 'getLSMediaContactProfilePictureLargeUrl']).catch(() => {});
    const newest = chats
      .map((chat) => ({ chat, at: Number(int64(chat.lastActivityTimestampMs)) }))
      .sort((a, b) => b.at - a.at)
      .slice(0, limit);
    return Promise.all(newest.map(async ({ chat, at }) => {
      const group = fbModules.require('LSMessagingThreadTypeUtil')?.isGroup?.(chat.threadType) === true;
      const contact = group ? null : await contactOf(ReQL, db, chat);
      const own = typeof chat.threadPictureUrl === 'string' ? chat.threadPictureUrl : null;
      const url = own ?? (contact ? contactPicture(contact) : null);
      const unread = isUnread(chat);
      const detail = unread ? await unreadDetail(ReQL, db, chat, group).catch(() => NO_DETAIL) : NO_DETAIL;
      return {
        thread: String(int64(chat.threadKey)),
        title: String(chat.threadName || contact?.name || ''),
        snippet: typeof chat.snippet === 'string' ? chat.snippet : '',
        picture: typeof url === 'string' ? url : null,
        at,
        group,
        unread,
        ...detail,
      };
    }));
  };

  return {
    // The signed-in user's own profile picture, as a URL; null when unknown.
    async selfPictureUrl() {
      const me = fbModules.require('CurrentUserInitialData')?.USER_ID;
      if (!me || me === '0') return null;
      await fbModules.load(['getLSMediaContactProfilePictureUrl', 'getLSMediaContactProfilePictureLargeUrl']).catch(() => {});
      const { ReQL, db } = await database();
      const contact = await row(ReQL, db.tables.contacts, idKey(me));
      if (!contact) return null;
      const url = picture('getLSMediaContactProfilePictureUrl', contact) ?? picture('getLSMediaContactProfilePictureLargeUrl', contact);
      return typeof url === 'string' ? url : null;
    },
    // Ids of the chats Messenger counts as unread, as the test behind its own
    // "Unread message" marker decides, muted chats left out (as the badge in
    // Facebook's top bar leaves them out).
    async unreadThreadIds() {
      const { chats } = await unreadChats();
      return chats.map((chat) => String(int64(chat.threadKey)));
    },
    // The unread chats, newest first, as the chat heads list them:
    // { thread, title, snippet, picture, at, group }. A one-to-one chat is
    // keyed by the other person's id, so that contact names and draws it.
    async unreadSummaries(limit = 20) {
      const { ReQL, db, chats } = await unreadChats();
      return summarize(ReQL, db, chats, limit, () => true);
    },
    // One chat as { thread, title, snippet, picture, at, group }; null when
    // the database does not hold it.
    async chat(thread) {
      const { ReQL, db } = await database();
      const found = await row(ReQL, db.tables.threads, idKey(thread));
      if (!found) return null;
      return (await summarize(ReQL, db, [found], 1, () => false))[0];
    },
    // The newest chats whether read or not, for the main bubble of the heads;
    // `unread` says which of them are (muted chats are never unread here).
    async recentSummaries(limit = 15) {
      await fbModules.load(['MWPIsThreadUnread']).catch(() => {});
      const isUnread = fbModules.require('MWPIsThreadUnread')?.isThreadUnreadForViewer;
      const { ReQL, db } = await database();
      const all = await ReQL.toArrayAsync(ReQL.fromTableAscending(db.tables.threads));
      return summarize(ReQL, db, all, limit,
        (chat) => typeof isUnread === 'function' && isUnread(chat) === true && !isMuted(chat));
    },
    // The chats the database holds, newest first: { thread, title, snippet,
    // at, group, unread, muted }. Read for the agent bridge (57-mcp.js).
    async chats(limit = 30) {
      const { ReQL, db } = await database();
      await fbModules.load(['MWPIsThreadUnread']).catch(() => {});
      const isUnread = fbModules.require('MWPIsThreadUnread')?.isThreadUnreadForViewer;
      const all = await ReQL.toArrayAsync(ReQL.fromTableAscending(db.tables.threads));
      const typeUtil = fbModules.require('LSMessagingThreadTypeUtil');
      const newest = all
        .map((chat) => ({ chat, at: Number(int64(chat.lastActivityTimestampMs)) }))
        .sort((a, b) => b.at - a.at)
        .slice(0, limit);
      return Promise.all(newest.map(async ({ chat, at }) => {
        const group = typeUtil?.isGroup?.(chat.threadType) === true;
        // A one-to-one chat has no name of its own: it is the other person's.
        const contact = chat.threadName || group
          ? null
          : await row(ReQL, db.tables.contacts, chat.threadKey).catch(() => null);
        return {
          thread: String(int64(chat.threadKey)),
          title: String(chat.threadName || contact?.name || ''),
          snippet: typeof chat.snippet === 'string' ? chat.snippet : '',
          at,
          group,
          unread: typeof isUnread === 'function' ? isUnread(chat) === true : false,
          muted: isMuted(chat),
        };
      }));
    },
    // The newest messages of one chat that the database holds, oldest first:
    // { id, sender, sender_name, mine, text, at }. Messenger loads a chat's
    // history into the database as it is scrolled, so a chat never opened
    // here may have few.
    async messages(thread, limit = 20) {
      const { ReQL, db } = await database();
      if (!db.tables.messages) throw new Error('shape-mismatch');
      const rows = await ReQL.toArrayAsync(
        ReQL.fromTableAscending(db.tables.messages).getKeyRange(idKey(thread)));
      const me = String(fbModules.require('CurrentUserInitialData')?.USER_ID ?? '');
      const newest = rows
        .map((message) => ({ message, at: Number(int64(message.timestampMs)) }))
        .sort((a, b) => a.at - b.at)
        .slice(-limit);
      const names = new Map();
      const nameOf = async (message) => {
        const sender = String(int64(message.senderId));
        if (!names.has(sender)) {
          const contact = await row(ReQL, db.tables.contacts, message.senderId).catch(() => null);
          names.set(sender, String(contact?.name || ''));
        }
        return names.get(sender);
      };
      return Promise.all(newest.map(async ({ message, at }) => {
        const sender = String(int64(message.senderId));
        return {
          id: String(message.messageId ?? ''),
          sender,
          sender_name: await nameOf(message),
          mine: sender === me,
          text: typeof message.text === 'string' ? message.text : '',
          at,
        };
      }));
    },
    // Whether a message needs no notification: sent long ago, or in a chat
    // already read past it (on another device, say).
    async isOldNews(db, message) {
      const sent = int64(message?.timestampMs);
      if (sent && serverNow() - Number(sent) > LATE_MS) return true;
      const ReQL = fbModules.require('ReQL');
      const chat = await row(ReQL, db.tables.threads, message.threadKey);
      return Boolean(chat && sent) && int64(chat.lastReadWatermarkTimestampMs) >= sent;
    },
    // Who sent a message and where: { thread, sender, group }. Messenger's own
    // notification carries only a title and text.
    async messageDetails(db, message) {
      const ReQL = fbModules.require('ReQL');
      const [chat, contact, participant] = await Promise.all([
        row(ReQL, db.tables.threads, message.threadKey),
        row(ReQL, db.tables.contacts, message.senderId),
        row(ReQL, db.tables.participants, message.threadKey, message.senderId),
      ]);
      if (!chat || !contact) return null;
      const isGroup = fbModules.require('LSMessagingThreadTypeUtil')?.isGroup?.(chat.threadType) === true;
      return {
        thread: String(int64(message.threadKey)),
        sender: participant?.nickname || contact.name || '',
        group: isGroup ? (chat.threadName || null) : null,
      };
    },
  };
})();
