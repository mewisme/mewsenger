// Inside the chat panel (see panel.rs) only the conversation shows: the chat
// list and the pane edges are hidden while the app marks the page.
const PANEL_MARK = 'data-mew-panel';
const PANEL_CSS = `
  html[${PANEL_MARK}] [data-mew-list],
  html[${PANEL_MARK}] [data-mew-chat-row] > :nth-child(2),
  html[${PANEL_MARK}] .mew-pane-edge { display: none !important; }
  /* The conversation fills the panel: no margin or card edge around it. */
  html[${PANEL_MARK}] :has([role="main"]), html[${PANEL_MARK}] body {
    padding: 0 !important; margin: 0 !important; gap: 0 !important; border-radius: 0 !important;
    min-width: 0 !important; max-width: none !important;
  }
  html[${PANEL_MARK}] [role="main"] { margin: 0 !important; border-radius: 0 !important; max-width: none !important; min-width: 0 !important; }
  /* Measured: the card is the 7th level below main, 16px in from the left, rounded. */
  html[${PANEL_MARK}] [role="main"] > * > * > * > * > * > * > * {
    margin-left: 0 !important; margin-right: 0 !important; border-radius: 0 !important;
  }
  /* Measured: the chat list the back arrow opens is a card 16px in from the left, rounded. */
  html[${PANEL_MARK}] [role="navigation"] { margin-left: 0 !important; border-radius: 0 !important; }
`;
let panelStyled = false;
window.__mewSetPanel = (on) => {
  try {
    withRoot((root) => {
      if (!panelStyled) {
        panelStyled = true;
        const style = document.createElement('style');
        style.textContent = PANEL_CSS;
        root.append(style);
      }
      root.toggleAttribute(PANEL_MARK, on === true);
      if (on === true) {
        // A photo open in the main window would cover the whole small panel in black.
        const viewer = document.querySelector('[role="dialog"] img');
        if (viewer) {
          const escape = { key: 'Escape', code: 'Escape', keyCode: 27, which: 27, bubbles: true, cancelable: true };
          (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', escape));
          document.dispatchEvent(new KeyboardEvent('keydown', escape));
        }
      }
    });
  } catch { /* The page is not ready; the next call marks it. */ }
};
