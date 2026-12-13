// A panel listing the active canvas's pages grouped by origin
// (scheme://host:port). A click on a page's row selects that page; the
// selected pages' rows are highlighted. Placed by the `origins` layout:
//   { "id": "origins", "type": "block", "size": { "px": 240 },
//     "content": { "mod": "origins" } }
import { View, div } from "gpui-kit";
import { v_flex, h_flex, Button } from "gpui-base";
import { state, run, colors, corner } from "specular";
import { groupPages, noOriginReason } from "./origin.js";

const ROW = 26;
const HEAD = 24;
const NO_ORIGIN = "No web origin";

function plural(n, word) {
  return `${n} ${word}${n === 1 ? "" : "s"}`;
}

function pageRow(page, selected, reason, k) {
  const name = page.label || page.url || "Untitled page";
  return Button.new(`origins.page.${page.id}`)
    .h(ROW)
    .mx(4)
    .pl(16)
    .pr(8)
    .flex()
    .items_center()
    .gap(8)
    .rounded(corner(4))
    .when(selected, (el) => el.bg(k.on).text_color(k.onText))
    .hover((el) => el.bg(k.hover).text_color(k.hoverText))
    .on_click(() => run("edit.select", { ids: [page.id] }))
    .child(div().flex_1().min_w(0).truncate().child(name))
    .when(reason != null, (el) => el.child(div().text_size(11).text_color(k.textMuted).child(reason)));
}

function group(entry, picked, k) {
  const title = entry.origin == null ? NO_ORIGIN : entry.origin;
  return v_flex()
    .pb(6)
    .child(
      h_flex()
        .h(HEAD)
        .px(12)
        .gap(8)
        .items_center()
        .text_size(11)
        .text_color(k.textMuted)
        .child(div().flex_1().min_w(0).truncate().font_weight(600).child(title))
        .child(div().child(String(entry.pages.length))),
    )
    .children(entry.pages.map((page) =>
      pageRow(page, picked.has(page.id), entry.origin == null ? noOriginReason(page.url) : null, k)));
}

export default class Origins extends View {
  render() {
    const k = colors();
    const items = state("canvas/items") || [];
    const selection = state("selection") || { ids: [], edges: [] };
    const picked = new Set(selection.ids);
    const groups = groupPages(items);
    const pages = groups.reduce((n, each) => n + each.pages.length, 0);
    const origins = groups.filter((each) => each.origin != null).length;
    return v_flex()
      .id("origins")
      .size_full()
      .bg(k.sidebar)
      .border_l_1()
      .border_color(k.sidebarRule)
      .text_color(k.text)
      .child(
        h_flex()
          .h(36)
          .px(12)
          .items_center()
          .border_b_1()
          .border_color(k.sidebarRule)
          .child(div().flex_1().font_weight(600).child("Pages by origin"))
          .child(div().text_size(11).text_color(k.textMuted)
            .child(`${plural(pages, "page")}, ${plural(origins, "origin")}`)),
      )
      .child(
        v_flex()
          .id("origins.list")
          .flex_1()
          .min_h(0)
          .overflow_y_scroll()
          .py(6)
          .children(groups.length === 0
            ? [div().px(12).py(8).text_color(k.textMuted).child("No pages on this canvas")]
            : groups.map((entry) => group(entry, picked, k))),
      );
  }
}
