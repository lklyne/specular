// What the browser keeps for an edit link (ADR 0065): the clipboard, in the
// app's own format so copy and paste work between the browser and the
// desktop, and the tool defaults, kept in this browser only.

const TOOL_DEFAULTS_KEY = "specular.toolDefaults";
const MAC = /^(Mac|iP)/.test(navigator.platform);

function typing(target) {
  return (
    target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement || Boolean(target?.isContentEditable)
  );
}

/**
 * Wires the viewer to the clipboard. A copy or cut is written with
 * `navigator.clipboard.writeText`, and by the `copy` or `cut` event where
 * that is refused (a key fires one itself). A paste is the files the `paste`
 * event carries, handed to `pasteFiles`, or else its text; the menu's Paste
 * reads the clipboard's text, which it offers only where the browser has
 * `readText`. `tell` shows a short note.
 */
export function wireClipboard(viewer, tell, pasteFiles) {
  /** Text waiting for the next copy or cut event. */
  let copying = null;
  viewer.set_clipboard_readable(typeof navigator.clipboard?.readText === "function");

  for (const kind of ["copy", "cut"]) {
    document.addEventListener(kind, (event) => {
      if (copying === null || typing(event.target)) return;
      event.clipboardData.setData("text/plain", copying);
      event.preventDefault();
      copying = null;
    });
  }
  document.addEventListener("paste", (event) => {
    if (!viewer.can_edit() || typing(event.target) || document.querySelector("dialog[open]")) return;
    event.preventDefault();
    const files = [...(event.clipboardData?.files ?? [])];
    if (files.length) return pasteFiles(files);
    const text = event.clipboardData?.getData("text/plain");
    if (text) viewer.paste_text(text);
  });

  function write(text) {
    copying = text;
    const fallback = () => {
      copying = text;
      if (!document.execCommand("copy")) tell("The browser did not let the canvas copy.");
    };
    if (!navigator.clipboard?.writeText) return fallback();
    navigator.clipboard.writeText(text).then(() => {
      // Written: a later copy event is the browser's own.
      if (copying === text) copying = null;
    }, fallback);
  }

  async function read() {
    try {
      const text = await navigator.clipboard.readText();
      if (text) viewer.paste_text(text);
    } catch {
      tell(`The browser did not let the menu read the clipboard. Paste with ${MAC ? "⌘V" : "Ctrl+V"}.`);
    }
  }

  return {
    /**
     * Writes what the viewer copied and reads what it asked for. Call it
     * from the input that asked, while the browser counts it as the
     * person's. Returns whether anything was copied: a key that copied
     * must not be prevented, so its own copy or cut event follows.
     */
    flush() {
      const writes = viewer.take_clipboard_writes();
      if (writes.length) write(writes[writes.length - 1]);
      if (viewer.take_clipboard_read()) read();
      return writes.length > 0;
    },
  };
}

/** Starts the viewer's tools with the defaults this browser kept. */
export function restoreToolDefaults(viewer) {
  try {
    const saved = localStorage.getItem(TOOL_DEFAULTS_KEY);
    if (saved) viewer.set_tool_defaults(saved);
  } catch {
    // Storage is off in this browser: the tools start as the app's.
  }
}

/** Keeps the tool defaults, when they changed, for the next visit. */
export function keepToolDefaults(viewer) {
  const defaults = viewer.take_tool_defaults();
  if (!defaults) return;
  try {
    localStorage.setItem(TOOL_DEFAULTS_KEY, defaults);
  } catch {
    // A private window keeps nothing; the next visit starts as the app's.
  }
}
