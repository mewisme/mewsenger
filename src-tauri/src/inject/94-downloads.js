// In a chat that is not end-to-end encrypted, Download links to the photo or
// video on Facebook's CDN, another site, so the browser opens a new window
// instead of downloading. The page fetches the file instead (the CDN allows
// that without cookies) and saves it from a blob: under the CDN's file name.
// If the fetch fails, the click runs again untouched.
let cdnDownloadRetry = null;

const cdnDownloadName = (url) => {
  let name = url.pathname.split('/').pop() || '';
  try {
    name = decodeURIComponent(name);
  } catch {
    // keep the encoded name
  }
  return name || 'download';
};

const cdnDownloadSave = async (url) => {
  const response = await fetch(url.href, { credentials: 'omit' });
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  const blobUrl = URL.createObjectURL(await response.blob());
  const saver = document.createElement('a');
  saver.href = blobUrl;
  saver.download = cdnDownloadName(url);
  document.body.append(saver);
  saver.click();
  saver.remove();
  setTimeout(() => URL.revokeObjectURL(blobUrl), 60000);
};

document.addEventListener('click', (event) => {
  if (event.defaultPrevented || event.button !== 0) return;
  const link = event.target instanceof Element
    ? event.target.closest('a[download][href]') : null;
  if (!link || link === cdnDownloadRetry) return;

  let url;
  try {
    url = new URL(link.href, location.href);
  } catch {
    return;
  }
  if (url.protocol !== 'https:' || !url.hostname.endsWith('.fbcdn.net')) return;

  event.preventDefault();
  cdnDownloadSave(url).catch((error) => {
    pageFailed('download', error);
    cdnDownloadRetry = link;
    try {
      link.click();
    } finally {
      cdnDownloadRetry = null;
    }
  });
}, true);

// A file on Facebook's CDN (not a photo or video preview) gets a menu of its
// own on right-click, with a save dialog that starts in the downloads folder:
// the page cannot offer one, so the app fetches the file (see downloads.rs).
const CDN_SAVE_TEXT = {
  en: 'Download…',
  vi: 'Tải xuống…',
};
let cdnSaveMenu = null;

const cdnSaveClose = () => {
  cdnSaveMenu?.remove();
  cdnSaveMenu = null;
};

const cdnFileLink = (target) => {
  const link = target.closest('a[href]');
  if (!link || link.querySelector('img, video, svg image')) return null;
  try {
    const url = new URL(link.href, location.href);
    // Photos and videos live on fbcdn.net, files sent as attachments on cdn.fbsbx.com.
    const host = url.hostname;
    return url.protocol === 'https:' && (host.endsWith('.fbcdn.net') || host === 'cdn.fbsbx.com') ? url : null;
  } catch {
    return null;
  }
};

const cdnSaveOpen = (url, x, y) => {
  cdnSaveClose();
  const lang = (document.documentElement?.lang || navigator.language || 'en').toLowerCase();
  const dark = document.documentElement.classList.contains('__fb-dark-mode') ||
    matchMedia('(prefers-color-scheme: dark)').matches;
  const item = document.createElement('button');
  item.type = 'button';
  item.textContent = CDN_SAVE_TEXT[lang.startsWith('vi') ? 'vi' : 'en'];
  item.style.cssText = 'all:unset;box-sizing:border-box;display:block;width:100%;padding:8px 12px;border-radius:6px;font:600 15px/20px system-ui,-apple-system,Segoe UI,sans-serif;cursor:pointer;white-space:nowrap;color:inherit';
  item.addEventListener('mouseenter', () => { item.style.background = dark ? 'rgba(255,255,255,.1)' : 'rgba(0,0,0,.07)'; });
  item.addEventListener('mouseleave', () => { item.style.background = ''; });
  item.addEventListener('click', () => {
    cdnSaveClose();
    send({ kind: 'save_file', url: url.href, name: cdnDownloadName(url) });
  });
  const menu = document.createElement('div');
  menu.style.cssText = `all:initial;box-sizing:border-box;position:fixed;display:block;width:max-content;height:auto;z-index:2147483647;min-width:140px;padding:6px;border-radius:10px;box-shadow:0 0 0 1px ${dark ? 'rgba(255,255,255,.08)' : 'rgba(0,0,0,.08)'},0 8px 24px rgba(0,0,0,.4);background:${dark ? '#242526' : '#fff'};color:${dark ? '#e4e6eb' : '#050505'}`;
  menu.append(item);
  document.body.append(menu);
  const box = menu.getBoundingClientRect();
  menu.style.left = `${Math.max(0, Math.min(x, innerWidth - box.width - 4))}px`;
  menu.style.top = `${Math.max(0, Math.min(y, innerHeight - box.height - 4))}px`;
  cdnSaveMenu = menu;
};

document.addEventListener('contextmenu', (event) => {
  if (!(event.target instanceof Element)) return;
  const url = cdnFileLink(event.target);
  if (!url) {
    cdnSaveClose();
    return;
  }
  event.preventDefault();
  event.stopImmediatePropagation();
  cdnSaveOpen(url, event.clientX, event.clientY);
}, true);
document.addEventListener('mousedown', (event) => {
  if (cdnSaveMenu && !cdnSaveMenu.contains(event.target)) cdnSaveClose();
}, { capture: true, passive: true });
document.addEventListener('keydown', (event) => { if (event.key === 'Escape') cdnSaveClose(); }, { capture: true, passive: true });
window.addEventListener('blur', cdnSaveClose, { passive: true });
document.addEventListener('scroll', cdnSaveClose, { capture: true, passive: true });
