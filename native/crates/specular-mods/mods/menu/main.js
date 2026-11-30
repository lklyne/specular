// The canvas's context menu, drawn from `panels/menu`: its items in
// sections with a line between them, each with its key. The window places
// it at the point the menu opened and closes it on a press outside or on
// Escape; a pick presses the item by its name, so a paste lands where the
// menu opened. A list among them (a page's Device, Frame and Frame color)
// is a row with a chevron that opens its choices beside the menu, under
// the pointer or on a press.
//
// A layout hides an item by listing its id in this mod's props:
//   { "mod": "menu", "props": { "hidden": ["menu.delete"] } }
import { View, div } from "gpui-kit";
import { h_flex, v_flex, Button } from "gpui-base";
import { state, props, run, colors, corner, Icon } from "specular";

const ROW = 24;
// The room round the rows: the padding and the line.
const EDGE = 5;
// A line between sections, with the room over and under it.
const RULE = 9;

function surface(k) {
  return v_flex()
    .min_w(200)
    .p(4)
    .rounded(corner(8))
    .bg(k.popup)
    .border_1()
    .border_color(k.popupBorder)
    .shadow_md()
    .text_color(k.text);
}

const rule = (k) => div().my(4).mx(4).h(1).bg(k.divider);

function row(id) {
  return Button.new(id)
    .h(ROW)
    .px(8)
    .gap(24)
    .flex()
    .flex_shrink_0()
    .items_center()
    .justify_between()
    .rounded(corner(4))
    .text_size(12);
}

// One thing to pick: its name, then its key, its size or its check.
function item(option, k) {
  const far = option.chord ?? option.trailing;
  const line = row(option.id)
    .disabled(!option.enabled)
    .child(div().whitespace_nowrap().child(option.face?.text ?? option.label))
    .when(far != null, (el) => el.child(div().text_color(k.textMuted).whitespace_nowrap().child(far)))
    .when(option.selected && far == null, (el) =>
      el.child(Icon.new(`${option.id}.check`, { name: "check", size: 12, color: k.text })));
  if (!option.enabled) return line.opacity(0.4);
  return line
    .when(option.selected && far != null, (el) => el.bg(k.on))
    .hover((el) => el.bg(k.hover))
    .on_click(() => run("control.press", { id: option.id }));
}

// The sections of a list: its rows, or the lists it holds.
function sections(content, hidden) {
  return (content || [])
    .map((section) =>
      section.options
        ? { options: section.options.options.filter((option) => !hidden.has(option.id)) }
        : { lists: (section.controls || []).filter((each) => each.kind === "dropdown" && !hidden.has(each.id)) })
    .filter((section) => (section.options || section.lists).length > 0);
}

export default class Menu extends View {
  init() {
    // The list open beside the menu, and the menu it was opened in.
    this.beside = null;
    this.openedIn = null;
  }

  // A list as a row of the menu: its name and a chevron.
  list(control, k) {
    const open = this.beside === control.id;
    const show = (cx) => {
      if (this.beside === control.id) return;
      this.beside = control.id;
      if (cx) cx.notify();
    };
    return div()
      .id(`${control.id}.hover`)
      .on_hover((hovered, cx) => hovered && show(cx))
      .child(
        row(control.id)
          .when(open, (el) => el.bg(k.hover))
          .hover((el) => el.bg(k.hover))
          .on_click((_, cx) => show(cx))
          .child(div().whitespace_nowrap().child(control.label))
          .child(Icon.new(`${control.id}.chevron`, { name: "chevron-right", size: 12, color: k.textMuted })),
      );
  }

  render() {
    const open = state("panels/menu");
    if (open == null) {
      this.beside = null;
      return div();
    }
    const opened = JSON.stringify(open.at ?? null);
    if (opened !== this.openedIn) {
      this.openedIn = opened;
      this.beside = null;
    }
    const hidden = new Set((props() || {}).hidden || []);
    const k = colors();
    const rows = [];
    // The list open beside the menu, and how far down its row is.
    let beside = null;
    let top = EDGE;
    const menu = (open.menu.controls || []).flatMap((control) => control.content || []);
    sections(menu, hidden).forEach((section, index) => {
      if (index > 0) {
        rows.push(rule(k));
        top += RULE;
      }
      for (const option of section.options || []) {
        rows.push(item(option, k));
        top += ROW;
      }
      for (const control of section.lists || []) {
        if (control.id === this.beside) beside = { control, top };
        rows.push(this.list(control, k));
        top += ROW;
      }
    });
    const main = surface(k).id("menu").children(rows);
    if (beside == null) return main;
    const choices = [];
    sections(beside.control.content, hidden).forEach((section, index) => {
      if (index > 0) choices.push(rule(k));
      for (const option of section.options || []) choices.push(item(option, k));
    });
    return h_flex()
      .items_start()
      .gap(2)
      .child(main)
      .child(surface(k).id(`${beside.control.id}.list`).mt(beside.top - EDGE).children(choices));
  }
}
