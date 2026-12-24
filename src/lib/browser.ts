/** Keys of the browser inside the window: reload, print, search, move the cursor through the text. */
const isBrowserKey = (e: KeyboardEvent) =>
  ["F3", "F5", "F7"].includes(e.key) || (e.ctrlKey && !e.altKey && ["r", "p", "f", "g"].includes(e.key.toLowerCase()));

/**
 * The window is a browser page. Reloading it, with F5 or the menu of a right click, would throw away
 * unfinished work without asking. The menu stays where text can be copied or pasted.
 */
export function turnOffBrowserFeatures() {
  window.addEventListener("keydown", (e) => isBrowserKey(e) && e.preventDefault(), { capture: true });
  window.addEventListener("contextmenu", (e) => {
    const field = e.target instanceof Element && e.target.closest("input, textarea");
    if (!field && !window.getSelection()?.toString()) e.preventDefault();
  });
}
