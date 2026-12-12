// The tool palette, drawn from the app's own models (ADR 0065): the tools'
// ribbon, the options of the tool in hand beside its button, the
// selection's dock and the context menu, as the desktop's toolbar, dock and
// menu mods draw them (native/crates/specular-mods/mods/). The viewer gives
// the models as JSON, cut to what the link may do (`WebViewer.chrome`), and
// every control is pressed back by its name. Only which list is open, and
// the text typed in a field, are kept here.

import { FONTS, INK, chordText, el, ids } from "./chrome-parts.js";

/**
 * Draws the palette into `root`, over the canvas. `module` is the viewer's
 * module (for the glyphs), `viewer` the viewer, and `beforeComment` is
 * waited for before the comment tool is armed. `afterPress` runs after
 * each press, while the browser still counts it as the person's input.
 */
export function createChrome({ root, module, viewer, canvas, beforeComment, afterPress }) {
  const glyphs = new Map();
  let model = null;
  /** The dropdown whose list is open, and the one open inside it. */
  let open = null;
  let more = null;
  /** The field being typed in, kept across a redraw. */
  let typing = null;
  let redrawing = false;
  const dark = window.matchMedia("(prefers-color-scheme: dark)");
  const theme = () => (dark.matches ? "dark" : "light");

  /** The glyph `icon` at `size` pixels square, as the Kit's `Icon` draws it. */
  function glyph(icon, { current = "tool", tint = null, palette = "soft", role = "fill", on = false, size = 20 } = {}) {
    const ink = INK[theme()][current];
    const key = JSON.stringify([icon, ink, tint, palette, role, on, theme()]);
    let svg = glyphs.get(key);
    if (svg === undefined) {
      svg =
        module.WebViewer.icon_svg(
          JSON.stringify(icon),
          ink,
          tint == null ? undefined : JSON.stringify(tint),
          palette,
          role,
          on,
          dark.matches,
        ) ?? "";
      glyphs.set(key, svg);
    }
    const span = el("span", "symbol");
    span.style.setProperty("--size", `${size}px`);
    span.innerHTML = svg;
    return span;
  }

  function paint(color, palette, role) {
    if (color == null) return "transparent";
    return module.WebViewer.paint(JSON.stringify(color), palette, role, dark.matches) ?? "transparent";
  }

  /** A press on a control: the viewer does what the control does. */
  async function press(id, { closes = true } = {}) {
    if (id === "tool.comment" && beforeComment) await beforeComment();
    if (closes) {
      open = null;
      more = null;
    }
    viewer.press(id);
    afterPress?.();
    redraw();
    if (closes) canvas.focus();
  }

  /** The name of a control and its key, shown over it. */
  function tip(node, label, chord, where = "above") {
    if (!label) return node;
    node.setAttribute("aria-label", label);
    const shown = chordText(chord);
    node.classList.add("has-tip");
    node.append(el("span", `tip ${where}`, label, shown ? el("kbd", null, shown) : null));
    return node;
  }

  function button(id, className) {
    const node = el("button", className);
    node.type = "button";
    node.dataset.id = id;
    return node;
  }

  // ---- Faces and controls ---------------------------------------------------

  /** A face's glyph size, as the desktop's dock sizes it: thin strokes read small. */
  function glyphSize(icon) {
    if (icon === "chevron-left" || icon === "chevron-right") return 18;
    if (icon === "reload" || icon === "stop") return 16;
    return 14;
  }

  function face(f, { on = false } = {}) {
    if (f == null) return el("span");
    const row = el("span", "face");
    // A face's colour is painted as ink, as the desktop's dock paints it.
    if (f.icon) {
      const size = glyphSize(f.icon);
      row.append(glyph(f.icon, { current: on ? "text" : "muted", tint: f.color ?? null, palette: "vivid", role: "ink", on, size }));
    }
    if (f.text) {
      const word = el("span", `word${on ? " on" : ""}`, f.text);
      if (f.font) word.style.fontFamily = FONTS[f.font] ?? "";
      row.append(word);
    }
    if (!f.icon && !f.text) row.append(dot(f.color ?? null, "vivid", "ink", 16));
    return row;
  }

  /** A dot of `color`, or the no-colour glyph when there is none. */
  function dot(color, palette, role, size) {
    if (color == null) return glyph("ban", { current: "ring", size });
    const node = el("span", "dot");
    node.style.width = node.style.height = `${size}px`;
    node.style.background = paint(color, palette, role);
    return node;
  }

  /** A selected swatch's ring: its own colour, unless too pale to see. */
  function ring(color, palette, role) {
    const css = color == null ? null : paint(color, palette, role);
    const rgb = css?.match(/rgb\((\d+) (\d+) (\d+)/);
    if (!rgb) return INK[theme()].ring;
    const [r, g, b] = rgb.slice(1).map(Number);
    return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255 > 0.92 ? INK[theme()].ring : css;
  }

  function control(c, where, { inList = false } = {}) {
    switch (c.kind) {
      case "button":
      case "toggle": {
        const node = button(c.id, `control${c.kind === "toggle" && c.on ? " raised" : ""}`);
        node.disabled = c.enabled === false;
        node.append(face(c.face, { on: c.kind === "toggle" && c.on }));
        if (inList && c.face?.icon && c.face?.text) node.classList.add("fills");
        node.addEventListener("click", () => press(c.id));
        return tip(node, c.label, c.chord, where);
      }
      case "dropdown":
        return inList ? dropdownRow(c) : dropdown(c, where);
      case "swatches": {
        const row = el("div", "swatches");
        for (const option of c.options) {
          const node = button(option.id, `swatch${option.selected ? " selected" : ""}`);
          node.disabled = c.enabled === false;
          if (option.selected) node.style.borderColor = ring(option.color ?? null, c.palette, c.role);
          node.append(dot(option.color ?? null, c.palette, c.role, 12));
          node.addEventListener("click", () => press(option.id, { closes: false }));
          row.append(tip(node, option.label, null, where));
        }
        return row;
      }
      case "stepper": {
        const step = (suffix, sign, enabled) => {
          const node = button(`${c.id}.${suffix}`, "step");
          node.disabled = enabled === false;
          node.textContent = sign;
          node.addEventListener("click", () => press(`${c.id}.${suffix}`, { closes: false }));
          return node;
        };
        return tip(
          el("div", "stepper", step("dec", "−", c.can_decrement), el("span", "value", c.value), step("inc", "+", c.can_increment)),
          c.label,
          null,
          where,
        );
      }
      case "field":
        return field(c);
      case "separator":
        return el("span", "separator");
      case "choices":
        return el("div", "choices", ...sections(c.content));
      default:
        return el("span");
    }
  }

  /** A line of text to type: Return or a press elsewhere sends it, Escape drops it. */
  function field(c) {
    const input = el("input", `field ${c.width ?? "medium"}`);
    input.dataset.field = c.id;
    input.value = typing?.id === c.id ? typing.text : c.value;
    if (c.placeholder) input.placeholder = c.placeholder;
    input.setAttribute("aria-label", c.label);
    if (c.caption) input.title = c.label;
    // Ends the typing: Return and a press elsewhere send the text, Escape
    // drops it. The keys go back to the canvas, except after a press
    // elsewhere, which took them.
    const end = (send, toCanvas) => {
      if (redrawing || typing?.id !== c.id) return;
      typing = null;
      if (send) viewer.submit_field(c.id, input.value);
      else viewer.field_closed(c.id);
      if (toCanvas) canvas.focus();
      redraw();
    };
    input.addEventListener("focus", () => (typing = { id: c.id, text: input.value }));
    input.addEventListener("input", () => typing && (typing.text = input.value));
    input.addEventListener("keydown", (event) => {
      if (event.key === "Enter") end(true, true);
      else if (event.key === "Escape") end(false, true);
      event.stopPropagation();
    });
    input.addEventListener("blur", () => end(true, false));
    const wrap = el("label", "field-wrap", c.caption ? el("span", "caption", c.caption) : null, input);
    return wrap;
  }

  // ---- Lists ----------------------------------------------------------------

  /** Whether a list's rows show a far-end value or key, so its current row is filled. */
  function detailed(content) {
    return content.some((section) =>
      (section.options?.options || []).some((option) => option.trailing != null || option.chord != null),
    );
  }

  function choice(option, rows) {
    const menu = rows === "menu";
    const closes = (option.fields || []).length === 0;
    const node = button(option.id, rows == null ? "cell" : "row");
    node.disabled = option.enabled === false;
    if (option.selected && !menu) node.classList.add("current");
    if (rows != null && option.face?.font) node.classList.add("tall");
    node.append(face(option.face, { on: option.selected || menu }));
    if (rows != null) {
      const far = el("span", "far");
      if (option.trailing != null) far.append(el("span", "trailing", option.trailing));
      if (option.selected && menu && option.chord == null) far.append(glyph("check", { current: "text", size: 12 }));
      if (!closes) far.append(...option.fields.map(field));
      if (option.chord != null) far.append(el("kbd", null, chordText(option.chord)));
      node.append(far);
    }
    node.addEventListener("click", (event) => {
      if (event.target.closest("input")) return;
      press(option.id, { closes });
    });
    return rows == null ? tip(node, option.label, option.chord) : node;
  }

  function segmented(title, options) {
    const track = el("div", "segments");
    for (const option of options) {
      const node = button(option.id, `segment${option.selected ? " raised" : ""}`);
      node.disabled = option.enabled === false;
      node.textContent = option.face?.text ?? option.label;
      node.addEventListener("click", () => press(option.id, { closes: false }));
      track.append(node);
    }
    return el("div", "segmented", el("span", "title", title), track);
  }

  function section(s, rows) {
    if (s.controls) return el("div", "controls-row", ...s.controls.map((c) => control(c, "above", { inList: true })));
    const { layout, options } = s.options;
    switch (layout.kind) {
      case "segmented":
        return segmented(layout.title, options);
      case "row":
        return el("div", "cells", ...options.map((option) => choice(option, null)));
      case "grid": {
        const grid = el("div", "cells grid", ...options.map((option) => choice(option, null)));
        grid.style.gridTemplateColumns = `repeat(${layout.columns}, 32px)`;
        return grid;
      }
      default:
        return el("div", "rows", ...options.map((option) => choice(option, rows)));
    }
  }

  /** A list's sections, a line between blocks; lines that each set one thing read as one block. */
  function sections(content) {
    const rows = detailed(content) ? "presets" : "menu";
    const out = [];
    content.forEach((one, index) => {
      out.push(section(one, rows));
      const next = content[index + 1];
      const seg = (s) => s?.options?.layout?.kind === "segmented";
      const opensMore = (s) => s?.controls?.length > 0 && s.controls.every((c) => c.kind === "dropdown");
      if (next && !(seg(one) && seg(next)) && !opensMore(next)) out.push(el("hr"));
    });
    return out;
  }

  /** A dropdown of a bar: its value and a caret, its list opening beside it. */
  function dropdown(c, where) {
    const isOpen = open === c.id;
    const trigger = button(c.id, `control trigger${isOpen ? " open" : ""}`);
    trigger.append(face(c.summary), glyph("chevron-down", { current: "muted", size: 12 }));
    trigger.setAttribute("aria-expanded", String(isOpen));
    trigger.addEventListener("click", () => {
      open = isOpen ? null : c.id;
      more = null;
      redraw();
    });
    const wrap = el("div", "dropdown", isOpen ? null : tip(trigger, c.label, null, where), isOpen ? trigger : null);
    if (isOpen) wrap.append(el("div", `list popup ${where === "below" ? "below" : "above"}`, ...sections(c.content)));
    return wrap;
  }

  /** A dropdown as a row of the list it is in, its own list opening to the side. */
  function dropdownRow(c) {
    const isOpen = more === c.id;
    const trigger = button(c.id, `row${isOpen ? " open" : ""}`);
    trigger.append(face(c.summary, { on: isOpen }), glyph("chevron-right", { current: isOpen ? "text" : "muted", size: 12 }));
    trigger.addEventListener("click", (event) => {
      event.stopPropagation();
      more = isOpen ? null : c.id;
      redraw();
    });
    const wrap = el("div", "dropdown-row", trigger);
    if (isOpen) wrap.append(el("div", "list popup beside", ...sections(c.content)));
    return wrap;
  }

  // ---- The places -----------------------------------------------------------

  function ribbon(bar, options) {
    const place = bar.place === "docked" ? "left" : bar.place;
    const upright = place === "left";
    const where = upright ? "right" : place === "top" ? "below" : "above";
    const node = el("div", `ribbon ${place}`);
    node.setAttribute("role", "toolbar");
    node.setAttribute("aria-label", "Tools");
    bar.groups.forEach((tools, index) => {
      if (index > 0) node.append(el("span", "separator"));
      for (const tool of tools) {
        const b = button(tool.id, `tool${tool.active ? " raised" : ""}`);
        b.setAttribute("aria-pressed", String(tool.active));
        const brush = tool.icon === "draw-pen-tool" || tool.icon === "draw-highlight-tool";
        b.append(
          glyph(tool.icon, {
            current: tool.active ? "strong" : "tool",
            tint: tool.tint,
            palette: brush ? "vivid" : "soft",
            role: brush ? "ink" : "fill",
            on: tool.active,
          }),
        );
        b.addEventListener("click", () => press(tool.id));
        const holder = el("div", "tool-holder");
        const opened = tool.active && options != null;
        holder.append(opened ? b : tip(b, tool.label, tool.chord, where));
        if (opened) {
          const panel = el("div", `tool-options ${place}`, ...options.controls.map((c) => control(c, where === "below" ? "below" : "above")));
          holder.append(panel);
        }
        node.append(holder);
      }
    });
    return node;
  }

  function dock(controls, below) {
    return el("div", `dock${below ? " under-ribbon" : ""}`, ...controls.map((c) => control(c, "below")));
  }

  function menu(open) {
    const node = el("div", "context-menu", ...open.menu.controls.map((c) => control(c, "right")));
    node.style.left = `${open.at[0]}px`;
    node.style.top = `${open.at[1]}px`;
    return node;
  }

  /** Keeps the menu inside the stage. */
  function fit(node) {
    const stage = root.getBoundingClientRect();
    const box = node.getBoundingClientRect();
    if (box.right > stage.right - 8) node.style.left = `${Math.max(8, box.left - stage.left - box.width)}px`;
    if (box.bottom > stage.bottom - 8) node.style.top = `${Math.max(8, box.top - stage.top - box.height)}px`;
  }

  function redraw() {
    if (!model) return;
    const shown = ids(model);
    if (open && !shown.has(open)) open = more = null;
    if (more && !shown.has(more)) more = null;
    // The field being typed in keeps the keys and its caret across a redraw.
    const active = document.activeElement?.dataset?.field;
    const focused = active && typing?.id === active ? active : null;
    const caret = focused ? [document.activeElement.selectionStart, document.activeElement.selectionEnd] : null;
    redrawing = true;
    const parts = [];
    const options = model.tool_options;
    parts.push(ribbon(model.toolbar, options));
    if (model.dock && model.dock.controls.length) parts.push(dock(model.dock.controls, model.toolbar.place === "top"));
    const menuNode = model.menu ? menu(model.menu) : null;
    if (menuNode) parts.push(menuNode);
    root.replaceChildren(...parts);
    if (menuNode) fit(menuNode);
    if (focused) {
      const input = root.querySelector(`[data-field="${CSS.escape(focused)}"]`);
      if (input) {
        input.focus();
        input.setSelectionRange(...caret);
      } else typing = null;
    }
    redrawing = false;
  }

  // A press outside an open list closes it; outside the menu, the menu.
  document.addEventListener(
    "pointerdown",
    (event) => {
      const inside = (selector) => event.target.closest?.(selector);
      if ((open || more) && !inside(".dropdown") && !inside(".dropdown-row")) {
        open = more = null;
        redraw();
      }
      if (model?.menu && !inside(".context-menu") && event.target !== canvas) {
        viewer.menu_closed();
      }
    },
    true,
  );
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && (open || more)) {
      open = more = null;
      redraw();
    }
  });
  dark.addEventListener("change", () => {
    glyphs.clear();
    redraw();
  });

  return {
    /** The palette changed: `json` is what `WebViewer.chrome` gave. */
    show(json) {
      model = JSON.parse(json);
      redraw();
    },
    /** The app asked for the field `id` to be given the keys, its text selected. */
    focusField(id) {
      const input = root.querySelector(`[data-field="${CSS.escape(id)}"]`);
      if (!input) return;
      input.focus();
      input.select();
    },
    press,
  };
}
