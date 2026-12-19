// While the window is not in front of the user (hidden in the tray, minimized,
// behind another program, or showing another account's tab) the page acts as
// if it had lost the focus, so Messenger does not mark chats as seen that
// nobody looked at. The app says when (see presence.rs); "stay unseen" in
// Settings turns this off.
let mewAway = false;
const realHasFocus = document.hasFocus.bind(document);
document.hasFocus = () => !(mewAway && mewPrefs.get('stayUnseen')) && realHasFocus();
const announceFocus = (name) => {
  try { window.dispatchEvent(new Event(name)); } catch { /* No events to send. */ }
};
window.__mewSetAway = (value) => {
  const next = value === true;
  if (next === mewAway) return;
  mewAway = next;
  if (!mewPrefs.get('stayUnseen')) return;
  // Messenger also follows the focus and blur events, not only hasFocus().
  if (next) announceFocus('blur');
  else if (realHasFocus()) announceFocus('focus');
};
mewPrefs.onChange(() => {
  if (mewAway && !mewPrefs.get('stayUnseen') && realHasFocus()) announceFocus('focus');
});
