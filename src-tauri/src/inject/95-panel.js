// Inside the chat panel (see panel.rs) only the conversation shows: the chat
// list and the pane edges are hidden while the app marks the page.
const PANEL_MARK = 'data-mew-panel';
const PANEL_CSS = `
  html[${PANEL_MARK}] [data-mew-list],
  html[${PANEL_MARK}] [data-mew-chat-row] > :nth-child(2),
  html[${PANEL_MARK}] .mew-pane-edge { display: none !important; }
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
    });
  } catch { /* The page is not ready; the next call marks it. */ }
};
