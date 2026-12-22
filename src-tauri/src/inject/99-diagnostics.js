// Tells the app when Messenger's page no longer looks as the other parts
// expect, so an update on Facebook's side is noticed (the app decides what to
// do with it; only the name of the probe is sent, nothing from the page).
// Hooks report themselves (30-fb-modules) and so does recovery (90-recover).
//
// A false alarm is worse than a miss, so a probe looks for a page that is
// clearly there while the selector finds nothing in it, only when signed in,
// on a chat, online and visible, and only once that held for `holdMs`.
if (typeof window.setInterval === 'function') {
  const DOM_CHECK = { tickMs: 30_000, holdMs: 30_000, gapMs: 90_000, settledMs: 60_000 };
  const loaded = Date.now();

  const dialogOpen = () => [...document.querySelectorAll('[role="dialog"]')].some(visible);
  const panelShown = () => Boolean(document.documentElement?.hasAttribute('data-mew-panel'));

  const probes = {
    // The list draws its rows, but none of them links to a chat.
    chat_list: () => !panelShown() &&
      !document.querySelector('a[href*="/t/"]') &&
      !document.querySelector('[role="navigation"] input[type="search"]')?.value &&
      [...document.querySelectorAll('[role="navigation"] [role="row"]')]
        .filter((row) => visible(row) && !row.querySelector('[data-visualcompletion="loading-state"]')).length >= 3,
    // The chat has a box to type in that composer() does not recognize. A chat
    // that cannot be answered has no box at all.
    composer: () => !composer() &&
      [...document.querySelectorAll('[role="main"] [contenteditable]:not([contenteditable="false"]), [role="main"] [role="textbox"]:not([contenteditable="false"])')]
        .some((el) => visible(el) && el.getAttribute('aria-disabled') !== 'true'),
    // A chat that can be typed in, without the message log or without message
    // ids on its many rows.
    message_list: () => {
      if (!composer() || document.querySelector('[role="main"] [data-visualcompletion="loading-state"]')) return false;
      if (!document.querySelector('[role="main"] [role="log"]')) return true;
      return !document.querySelector('[role="main"] [data-message-id]') &&
        document.querySelectorAll('[role="main"] [role="log"] [role="row"]').length >= 5;
    },
    // In the chat panel the conversation fills the width (see 95-panel).
    panel_layout: () => {
      if (!panelShown() || !composer()) return false;
      const main = document.querySelector('[role="main"]');
      const width = document.documentElement.clientWidth;
      if (!main || !(width > 0)) return false;
      const box = main.getBoundingClientRect();
      return box.width < width * 0.9;
    },
  };

  const signedInOnAChat = () => {
    if (document.hidden || navigator.onLine === false || !threadFrom(location.href)) return false;
    if (/^\/(?:login|checkpoint|recover|two_step_verification|cookie)(?:\/|$)/.test(location.pathname)) return false;
    const user = fbModules.require('CurrentUserInitialData')?.USER_ID;
    return Boolean(user) && user !== '0' && !document.querySelector('input[type="password"]') && !dialogOpen();
  };

  const since = new Map();
  const reported = new Set();
  let lastCheck = 0;
  let lastPath = null;
  const check = () => {
    try {
      const now = Date.now();
      // A sleep or another chat starts the waiting over.
      if (now - lastCheck > DOM_CHECK.gapMs || location.pathname !== lastPath) since.clear();
      lastCheck = now;
      lastPath = location.pathname;
      if (now - loaded < DOM_CHECK.settledMs || !signedInOnAChat()) {
        since.clear();
        return;
      }
      for (const [feature, broken] of Object.entries(probes)) {
        if (reported.has(feature)) continue;
        if (!broken()) since.delete(feature);
        else if (!since.has(feature)) since.set(feature, now);
        else if (now - since.get(feature) >= DOM_CHECK.holdMs && send({ kind: 'diag', what: 'dom_mismatch', feature })) {
          reported.add(feature);
        }
      }
    } catch { /* A diagnostic must never disturb the page. */ }
  };
  window.setInterval(check, DOM_CHECK.tickMs);
}
