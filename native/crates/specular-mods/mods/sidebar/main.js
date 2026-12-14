// The sidebar, drawn from `panels/sidebar`: a section for each project
// (ADR 0062), a plain folder or a repo, with its canvases under it; then
// the section mods (`"section": "sidebar"`), such as Notes and Pages, where
// `SidebarSections` is placed. Each section folds at its head. Under the
// pointer a project's head shows a + for a new canvas in it and, at the far
// right, its fold chevron. The title row ends in the command palette and a
// circled + that opens a folder or a repo as a project. A click presses a
// row by its id, as the app's own sidebar does; a double click on a canvas
// types its new name in place, as the menu's Rename does. Each row and
// button marks its glyph with that id (`control`), so a scripted window
// clicks it by name. A right press on a canvas opens its menu at the
// pointer (`menu.open`). Resting the pointer on a project's
// head shows the project's card (the `project` mod) beside the sidebar as a
// hover card; a right press there opens the same card at once, to stay until
// a press outside.
//
// A layout hides a section or a row by listing its id in this mod's props:
//   { "mod": "sidebar", "props": { "hidden": ["sidebar.open"] } }
// On a block with a `material` it leaves its fill off.
import { View, div } from "gpui-kit";
import { h_flex, v_flex, Button } from "gpui-base";
import { state, props, run, colors, corner, openOverlay, Field, Icon, SidebarSections, Tip, WindowDrag } from "specular";

// The sizes are the app's own sidebar's (`kit/view/sidebar.rs`).
const ROW = 28;
// A canvas row's glyph starts where a project head's name does.
const ROW_LEFT = 12;
const ROW_RIGHT = 16;
const PILL_INSET = 4;
const CLEAR = "#00000000";
// The active row's rim, at half the divider's strength.
const RIM = 1;
// How far a field's text sits in from its edge: the app's small input's
// padding and its border.
const FIELD_INSET = 9;
// A look's colour may be `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`: its
// digits as `rrggbb` or `rrggbbaa`.
const digitsOf = (hex) => (hex.length <= 5 ? [...hex.slice(1)].map((d) => d + d).join("") : hex.slice(1));
const faint = (hex) => {
  const digits = digitsOf(hex);
  const alpha = digits.length === 8 ? parseInt(digits.slice(6), 16) : 255;
  return `#${digits.slice(0, 6)}${Math.round(alpha / 2).toString(16).padStart(2, "0")}`;
};
const HEAD = 36;
const HEAD_PAD = 12;
const HEAD_BUTTON = 22;
const ADD = 26;
const ICON = 14;
const CANVAS_ICON = 16;
const FOLD = 12;
const HOVERED = "project-head";
const TITLE = 38;
const TRAFFIC_LIGHTS = 86;
const PALETTE = "sidebar.palette";
// A `Button` sets a line height of 1.25, too short for descenders once a
// label clips to its box, so a label sets its own.
const LABEL_LINE = "18px";
const HEAD_TEXT = 11;

// A canvas row at rest: darker than a project head (`textMuted`), lighter
// than the row shown (`text`). `text` at this alpha, in both themes.
const ROW_ALPHA = "c8";
const rowText = (k) => `#${digitsOf(k.text).slice(0, 6)}${ROW_ALPHA}`;

const label = (text) => div().min_w(0).truncate().line_height(LABEL_LINE).child(text);

const press = (id) => run("control.press", { id });

// Opens the app's menu for a canvas where the pointer is.
const canvasMenu = (row) => (event) =>
  run("menu.open", { target: "canvas", id: row.canvas, at: [event.position.x, event.position.y] });

// A project's card beside its head, past the sidebar's right edge.
const CARD_GAP = 8;
const CARD_WIDTH = 300;
function cardSpec(section, event) {
  const head = event.bounds;
  const at = head
    ? [head.x + head.width + CARD_GAP, head.y]
    : [event.position.x + CARD_GAP, event.position.y];
  return { at, width: CARD_WIDTH, props: { project: section.project } };
}
const projectCard = (section) => (event) =>
  openOverlay("project", { kind: "popup", ...cardSpec(section, event) });

// The head under the pointer, and the one whose hover card has been asked
// for: the first move over a head asks, with the head's bounds to place it.
let hovering = null;
let asked = null;
const headHover = (section) => (hovered) => {
  if (hovered) {
    hovering = section.id;
  } else if (hovering === section.id) {
    hovering = null;
    asked = null;
    run("overlay.unhover", {});
  }
};
const headMove = (section) => (event) => {
  if (hovering !== section.id || asked === section.id) return;
  asked = section.id;
  run("overlay.hover", { mod: "project", ...cardSpec(section, event) });
};

// A glyph button's name under the pointer, over the whole button. Its box
// must be `relative()`. Not gpui-shell's `tooltip`, which shows nothing in
// the app's window.
const tip = (id, text, keys) => Tip.new(`${id}.tip`, { text, keys });

// The key that runs `command`, as the menus write it (`⌘B`): a person's
// own from keys.json first, else the app's, unless they took it away.
function keysFor(command) {
  const rows = state("keys") ?? [];
  const row = rows.find((each) => each.command === command && each.args == null);
  if (row == null) return undefined;
  const taken = rows.some(
    (each) => each.from === "keys.json" && each.command == null && each.keys === row.keys && each.context === row.context,
  );
  return taken ? undefined : row.keys;
}

// A glyph button in the title row, muted. The bar to drag the window by is
// under it: a second press must not reach it as a double click, which
// zooms the window. With `hoverColor` the glyph turns that under the
// pointer.
function titleButton(id, icon, text, keys, k, onPress, hoverColor = undefined) {
  return Button.new(id)
    .group(id)
    .relative()
    .size(28)
    .flex()
    .items_center()
    .justify_center()
    .rounded(corner(8))
    .hover((el) => el.bg(k.interactive))
    .on_click((_event, cx) => {
      if (cx) cx.stop_propagation();
      onPress();
    })
    .child(Icon.new(`${id}.glyph`, { control: id, name: icon, size: ICON, color: k.textMuted, hoverColor, group: id }))
    .child(tip(id, text, keys));
}

// Types a new name for a canvas in its own row: the app opens the row's
// name field (`row.rename`), which this sidebar draws while `row.renaming`.
const rename = (row) => run("canvas.begin-rename", { canvas: row.canvas });

// A canvas: its glyph and its name, muted until the pointer is on it or it
// is the one shown, which sits in a filled pill. The rim is there on every
// row, clear until active, so the pill does not shift the row by its width.
//
// While it is renamed the row is the name field's box: the pill, rimmed in
// the focus colour, round a field with no box of its own, set back by its
// inset so the name stays where the label was.
function canvasRow(row, k) {
  const active = row.active && !row.renaming;
  const pill = active || row.renaming;
  return Button.new(row.id)
    .group(row.id)
    .h(ROW)
    .flex_shrink_0()
    .mx(PILL_INSET)
    .pl(ROW_LEFT - PILL_INSET - RIM)
    .pr(ROW_RIGHT - PILL_INSET)
    .flex()
    .items_center()
    .gap(8)
    .rounded(corner(ROW / 2))
    .font_weight(500)
    .border(RIM)
    .border_color(row.renaming ? k.focusRing : active ? faint(k.divider) : CLEAR)
    .text_color(pill ? k.text : rowText(k))
    .when(pill, (el) => el.bg(k.on))
    .when(!active, (el) => el.hover((el) => el.text_color(k.text)))
    .on_click((event) => {
      if (row.renaming) return;
      if (event.click_count >= 2) rename(row);
      else press(row.id);
    })
    .on_mouse_down("right", canvasMenu(row))
    .child(
      Icon.new(`${row.id}.glyph`, { control: row.id, name: "canvas", size: CANVAS_ICON, color: pill ? k.text : rowText(k), hoverColor: k.text, group: row.id }),
    )
    .child(
      row.renaming
        ? div()
            .flex_1()
            .min_w(0)
            .ml(-FIELD_INSET)
            .child(Field.new(row.rename, { control: row.rename, background: CLEAR, border: CLEAR, focusRing: CLEAR }))
        : label(row.label).flex_1(),
    );
}

// A button on a project's head: a glyph in a box filled under the pointer.
// With no `onPress` (the chevron) a press on it is the head's, which folds,
// so its glyph carries the head's `control` mark.
function headButton(id, icon, size, text, k, onPress, control = id) {
  const button = Button.new(id)
    .relative()
    .size(HEAD_BUTTON)
    .flex()
    .flex_shrink_0()
    .items_center()
    .justify_center()
    .rounded(corner(6))
    .hover((el) => el.bg(k.interactive))
    .child(Icon.new(`${id}.glyph`, { control, name: icon, size, color: k.textMuted }))
    .child(tip(id, text));
  if (onPress == null) return button;
  return button.on_click((event, cx) => {
    // The project head under it has a press of its own.
    if (cx) cx.stop_propagation();
    onPress();
  });
}

// A project's head: its name and branch, which fold it. Under the pointer
// it shows a + for a new canvas in it and, at the far right, the chevron.
function projectHead(section, k) {
  const title = section.branch != null ? `${section.title} \u00b7 ${section.branch}` : section.title;
  return Button.new(section.id)
    .group(HOVERED)
    .h(ROW)
    .flex_shrink_0()
    .px(HEAD_PAD)
    .flex()
    .items_center()
    .gap(4)
    .text_size(HEAD_TEXT)
    .font_weight(500)
    .text_color(k.textMuted)
    .on_click(() => press(section.id))
    .on_mouse_down("right", projectCard(section))
    .child(label(title).flex_1())
    .child(
      h_flex()
        .flex_shrink_0()
        .gap(2)
        .invisible()
        .group_hover(HOVERED, (el) => el.visible())
        .child(headButton(section.add, "plus", ICON, "New canvas in this project", k, () => press(section.add)))
        .child(
          section.folded
            ? headButton(`${section.id}.fold`, "chevron-right", FOLD, "Expand project", k, undefined, section.id)
            : headButton(`${section.id}.fold`, "chevron-down", FOLD, "Collapse project", k, undefined, section.id),
        ),
    );
}

// A `Button` hears no hover or move, so the head sits in a box that does.
function hoverable(section, k) {
  return div()
    .id(`${section.id}.hover`)
    .on_hover(headHover(section))
    .on_mouse_move(headMove(section))
    .child(projectHead(section, k));
}

function section(section, hidden, n, k) {
  const out = v_flex().flex_shrink_0().when(n > 0, (el) => el.pt(12)).child(hoverable(section, k));
  return out.children(section.rows.filter((row) => !hidden.has(row.id)).map((row) => canvasRow(row, k)));
}

// Canvases in no project: a head with a + for a new one, then the rows.
function canvases(section, model, hidden, k) {
  const head = h_flex()
    .h(HEAD)
    .flex_shrink_0()
    .px(HEAD_PAD)
    .gap(4)
    .items_center()
    .child(
      Button.new(section.id)
        .h(HEAD)
        .flex_1()
        .min_w(0)
        .flex()
        .items_center()
        .gap(6)
        .font_weight(500)
        .on_click(() => press(section.id))
        .child(label(section.title))
        .child(Icon.new(`${section.id}.glyph`, { control: section.id, name: section.folded ? "chevron-right" : "chevron-down", size: FOLD, color: k.text })),
    )
    .when(!hidden.has(model.add), (el) =>
      el.child(
        Button.new(model.add)
          .relative()
          .size(ADD)
          .flex()
          .flex_shrink_0()
          .items_center()
          .justify_center()
          .rounded(corner(8))
          .hover((el) => el.bg(k.interactive))
          .on_click(() => press(model.add))
          .child(Icon.new(`${model.add}.glyph`, { control: model.add, name: "plus", size: ICON, color: k.text }))
          .child(tip(model.add, "New canvas")),
      ),
    );
  const rows = section.folded ? [] : section.rows.filter((row) => !hidden.has(row.id)).map((row) => canvasRow(row, k));
  return v_flex().flex_shrink_0().child(head).children(rows);
}

export default class Sidebar extends View {
  render() {
    const model = state("panels/sidebar");
    const own = props() || {};
    const hidden = new Set(own.hidden || []);
    // On a material (the block's, which the host puts in the props) the
    // fill stays off so the material shows.
    const onMaterial = own.material != null;
    const k = colors();
    if (model == null) return div();
    // The notes and pages are the `notes` and `pages` section mods' to draw.
    const sections = model.sections.filter(
      (each) => !hidden.has(each.id) && each.kind !== "notes" && each.kind !== "pages",
    );
    const list = v_flex()
      .id("sidebar.list")
      .flex_1()
      .min_h_0()
      .overflow_y_scroll()
      .child(
        v_flex()
          .flex_shrink_0()
          .pt(8)
          .pb(8)
          .children(
            sections.map((each, n) => (each.kind === "project" ? section(each, hidden, n, k) : canvases(each, model, hidden, k))),
          ),
      )
      .child(SidebarSections.new("sidebar.sections", {}));
    const buttons = h_flex().gap(2).items_center();
    if (!hidden.has(PALETTE)) buttons.child(titleButton(PALETTE, "command", "Command palette", keysFor("app.command-palette"), k, () => run("app.command-palette", {})));
    if (!hidden.has(model.open)) buttons.child(titleButton(model.open, "circle-plus", "Open a folder or a repo as a project", keysFor("project.open"), k, () => press(model.open)));
    // While the sidebar reaches the window's top it is the title bar there:
    // the traffic lights, then its own toggle, bare bar to drag by, and the
    // palette and Open project at the right. Else those two head it. The
    // bare bar sits beside the buttons, never under them: a press on a
    // button reaches whatever is beneath it too, and two on the bar zoom
    // the window.
    const title =
      model.title == null
        ? h_flex().flex_shrink_0().h(TITLE).px(HEAD_PAD).justify_end().child(buttons)
        : h_flex()
            .flex_shrink_0()
            .h(TITLE)
            .items_center()
            .child(div().w(TRAFFIC_LIGHTS).h_full().flex_shrink_0().child(WindowDrag.new("sidebar.drag.lights", {})))
            .child(titleButton(model.title.id, model.title.icon, model.title.label, keysFor("view.toggle-sidebar"), k, () => press(model.title.id), k.toolbarText))
            .child(div().flex_1().h_full().child(WindowDrag.new("sidebar.drag", {})))
            .child(buttons)
            .child(div().w(HEAD_PAD).h_full().flex_shrink_0().child(WindowDrag.new("sidebar.drag.end", {})));
    return v_flex()
      .id("sidebar")
      .size_full()
      // On the window's glass the strip of glass before the card is the
      // edge; a fill of its own takes a line.
      .when(!onMaterial, (el) => el.bg(k.sidebar).border_r_1().border_color(k.popupBorder))
      .text_color(k.text)
      .child(title)
      .child(list);
  }
}
