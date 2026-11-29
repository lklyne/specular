// The sidebar, drawn from `panels/sidebar`: a section for each project
// (ADR 0062), a plain folder or a repo, with its canvases under it; then
// the section mods (`"section": "sidebar"`), such as Notes and Pages, where
// `SidebarSections` is placed. Each section folds at its head. Under the
// pointer a project's head shows a + for a new canvas in it and, at the far
// right, its fold chevron. The title row ends in the command palette and a
// circled + that opens a folder or a repo as a project. A click presses a
// row by its id, as the app's own sidebar does; a double click on a canvas
// asks for its new name in the `prompt` dialog.
// A right press on a canvas opens its menu at the pointer (`menu.open`),
// whose Rename types the name in place. Resting the pointer on a project's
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
const ROW_LEFT = 22;
const ROW_RIGHT = 16;
const HEAD = 36;
const HEAD_PAD = 12;
const HEAD_BUTTON = 22;
const ADD = 26;
const ICON = 14;
const FOLD = 12;
const HOVERED = "project-head";
const TITLE = 38;
const TRAFFIC_LIGHTS = 86;
const PALETTE = "sidebar.palette";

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
const tip = (id, text) => Tip.new(`${id}.tip`, { text });

// A glyph button in the title row, muted. The bar to drag the window by is
// under it: a second press must not reach it as a double click, which
// zooms the window. With `hoverColor` the glyph turns that under the
// pointer.
function titleButton(id, icon, text, k, onPress, hoverColor = undefined) {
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
    .child(tip(id, text));
}

function rename(row) {
  openOverlay("prompt", {
    id: "sidebar.rename",
    props: {
      title: "Rename canvas",
      value: row.label,
      confirm: "Rename",
      command: "canvas.rename",
      args: { canvas: row.canvas },
      key: "name",
    },
  });
}

// A canvas: its glyph, its name, and a check while it is the one shown.
function canvasRow(row, k) {
  return Button.new(row.id)
    .h(ROW)
    .flex_shrink_0()
    .pl(ROW_LEFT)
    .pr(ROW_RIGHT)
    .flex()
    .items_center()
    .gap(8)
    .hover((el) => el.bg(k.interactiveHover))
    .on_click((event) => {
      if (row.renaming) return;
      if (event.click_count >= 2) rename(row);
      else press(row.id);
    })
    .on_mouse_down("right", canvasMenu(row))
    .child(Icon.new(`${row.id}.glyph`, { name: "file", size: ICON, color: k.textMuted }))
    .child(
      row.renaming
        ? div().flex_1().min_w(0).child(Field.new(row.rename, { control: row.rename }))
        : div().flex_1().min_w(0).truncate().child(row.label),
    )
    .when(row.active && !row.renaming, (el) =>
      el.child(Icon.new(`${row.id}.check`, { name: "check", size: ICON, color: k.text })),
    );
}

// A button on a project's head: a glyph in a box filled under the pointer.
// With no `onPress` (the chevron) a press on it is the head's, which folds.
function headButton(id, icon, size, text, k, onPress) {
  const button = Button.new(id)
    .relative()
    .size(HEAD_BUTTON)
    .flex()
    .flex_shrink_0()
    .items_center()
    .justify_center()
    .rounded(corner(6))
    .hover((el) => el.bg(k.interactive))
    .child(Icon.new(`${id}.glyph`, { name: icon, size, color: k.textMuted }))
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
    .text_color(k.textMuted)
    .on_click(() => press(section.id))
    .on_mouse_down("right", projectCard(section))
    .child(div().flex_1().min_w(0).truncate().child(title))
    .child(
      h_flex()
        .flex_shrink_0()
        .gap(2)
        .invisible()
        .group_hover(HOVERED, (el) => el.visible())
        .child(headButton(section.add, "plus", ICON, "New canvas in this project", k, () => press(section.add)))
        .child(
          section.folded
            ? headButton(`${section.id}.fold`, "chevron-right", FOLD, "Expand project", k)
            : headButton(`${section.id}.fold`, "chevron-down", FOLD, "Collapse project", k),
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
        .child(div().min_w(0).truncate().child(section.title))
        .child(Icon.new(`${section.id}.glyph`, { name: section.folded ? "chevron-right" : "chevron-down", size: FOLD, color: k.text })),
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
          .child(Icon.new(`${model.add}.glyph`, { name: "plus", size: ICON, color: k.text }))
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
    if (!hidden.has(PALETTE)) buttons.child(titleButton(PALETTE, "command", "Command palette", k, () => run("app.command-palette", {})));
    if (!hidden.has(model.open)) buttons.child(titleButton(model.open, "circle-plus", "Open a folder or a repo as a project", k, () => press(model.open)));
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
            .child(titleButton(model.title.id, model.title.icon, model.title.label, k, () => press(model.title.id), k.toolbarText))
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
