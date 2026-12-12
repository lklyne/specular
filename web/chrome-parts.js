// What the palette (chrome.js) draws with: the glyphs' colours, the
// typefaces a font choice previews in, keys as a keyboard without Command
// writes them, and the names of a model's controls.

const MAC = /^(Mac|iP)/.test(navigator.platform);

/** The colours a glyph is drawn in, as the Kit's theme has them (`kit/theme.rs`). */
export const INK = {
  light: { tool: "#52525c", strong: "#18181b", text: "#303030", muted: "#818181", ring: "#71717a" },
  dark: { tool: "#d4d4d8", strong: "#f4f4f5", text: "#f4f4f5", muted: "#a7a5a6", ring: "#9f9fa9" },
};

/** A key as the desktop writes it, in the words of a keyboard without Command. */
export function chordText(chord) {
  if (!chord || MAC) return chord;
  return chord.replace("⌥", "Alt+").replace("⇧", "Shift+").replace("⌘", "Ctrl+");
}

/** The typeface a font choice previews in. */
export const FONTS = {
  sans: "Inter, ui-sans-serif, system-ui, sans-serif",
  mono: "ui-monospace, SFMono-Regular, Menlo, monospace",
  hand: "'Comic Sans MS', 'Chalkboard SE', cursive",
};

/** An element of `tag` with `className`, holding `children`. */
export function el(tag, className, ...children) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  node.append(...children.filter((child) => child != null));
  return node;
}

/** Every control name in a model or a part of one. */
export function ids(value, out = new Set()) {
  if (Array.isArray(value)) value.forEach((each) => ids(each, out));
  else if (value && typeof value === "object") {
    if (typeof value.id === "string") out.add(value.id);
    Object.values(value).forEach((each) => ids(each, out));
  }
  return out;
}
