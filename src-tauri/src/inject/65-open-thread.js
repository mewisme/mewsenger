// Opens a conversation from a native toast without reloading the page.
// A full navigation would restart the whole Messenger app, so the page's own
// router is used: a link to the thread already in the DOM is clicked (the
// router handles it), otherwise the history entry is pushed and the router
// is told through popstate.
window.__mewOpenThread = (href) => {
  let target;
  try { target = new URL(href, location.href); } catch { return false; }
  if (!window.__MEW_SITE__.app_hosts.includes(target.hostname)) return false;
  if (target.origin !== location.origin) return false;
  const trim = (path) => path.replace(/\/+$/, '');
  const wanted = trim(target.pathname);
  if (trim(location.pathname) === wanted) return true;
  const link = [...document.querySelectorAll('a[href]')]
    .find((a) => { try { return trim(new URL(a.href, location.href).pathname) === wanted; } catch { return false; } });
  if (link) {
    link.click();
    return true;
  }
  history.pushState(history.state, '', target.pathname + target.search);
  window.dispatchEvent(new PopStateEvent('popstate', { state: history.state }));
  return true;
};
