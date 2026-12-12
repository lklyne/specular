// A pinstriped title bar for the System 7 theme, in place of the window's own
// buttons: a square close box at the left, the canvas's name centred
// between runs of stripes, and zoom and collapse boxes at the right. The
// bare bar drags the window.
import { View, div } from "gpui-kit";
import { h_flex, v_flex, Button } from "gpui-base";
import { state, run, colors, WindowDrag } from "specular";

const STRIPES = 6;
const BOX = 13;
// Clear of the window's rounded top corners, which the layout's
// window_border outlines.
const INSET = 14;

function stripes(k) {
  const lines = [];
  for (let i = 0; i < STRIPES; i++) {
    lines.push(div().h(1).w_full().bg(k.divider));
  }
  return v_flex().flex_1().gap(1).children(lines);
}

// A stretch of bare bar to drag by, drawn over by `face`. The bar goes
// beside the boxes, never under them: a press on a box reaches whatever is
// beneath it too, and two on the bar zoom the window.
function bare(id, face, grow) {
  return div()
    .relative()
    .when(grow, (el) => el.flex_1())
    .h_full()
    .flex()
    .items_center()
    .child(face)
    .child(div().absolute().inset_0().child(WindowDrag.new(id, {})));
}

// A square title-bar box; `inner` draws the zoom box's smaller square.
function box(id, command, k, inner) {
  return Button.new(id)
    .size(BOX)
    .flex_shrink_0()
    .relative()
    .bg(k.toolbar)
    .border_1()
    .border_color(k.text)
    .hover((el) => el.bg(k.hover))
    .on_click(() => run(command))
    .when(inner, (el) => el.child(div().absolute().left(0).top(0).size(6).border_r_1().border_b_1().border_color(k.text)));
}

// The collapse box: a square with a bar across its middle.
function collapse(id, k) {
  return Button.new(id)
    .size(BOX)
    .flex_shrink_0()
    .flex()
    .flex_col()
    .justify_center()
    .bg(k.toolbar)
    .border_1()
    .border_color(k.text)
    .hover((el) => el.bg(k.hover))
    .on_click(() => run("app.minimize"))
    .child(div().w_full().h(3).border_t_1().border_b_1().border_color(k.text));
}

export default class Title extends View {
  render() {
    const k = colors();
    const info = state("canvas/info") || {};
    return div()
      .id("title")
      .relative()
      .size_full()
      .bg(k.toolbar)
      .border_b_1()
      .border_color(k.text)
      .child(
        h_flex()
          .relative()
          .size_full()
          .px(INSET)
          .gap(6)
          .items_center()
          .text_color(k.text)
          .child(box("title.close", "window.close", k, false))
          .child(bare("title.drag.left", stripes(k), true))
          .child(bare("title.drag.name", div().px(8).whitespace_nowrap().child(info.name || "Untitled"), false))
          .child(bare("title.drag.right", stripes(k), true))
          .child(box("title.zoom", "window.zoom", k, true))
          .child(collapse("title.collapse", k)),
      );
  }
}
