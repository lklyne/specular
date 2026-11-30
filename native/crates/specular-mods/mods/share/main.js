// The Share button at the end of the tab row, and its popover, drawn from
// `panels/share`: which link to share (the choices open in place, under
// their row), then Generate link; once the links are made, the link with
// Copy beside it, how the uploads go, and Stop sharing. A choice runs
// `share.access`, Generate link `share.generate`, Copy `share.copy-link`
// and Stop sharing `share.stop`. Copy reads "Copied" until the popover
// closes or the access changes.
//
// A layout hides a piece by listing its id in this mod's props:
//   { "mod": "share", "props": { "hidden": ["share.access"] } }
import { View, div } from "gpui-kit";
import { h_flex, v_flex, Button, Popover } from "gpui-base";
import { state, props, run, colors, corner, Icon, Spinner } from "specular";

const RADIUS = 8;
const WIDTH = 300;
const ROW = 34;

// The scope `share.access` takes for an access choice's id.
function scope(id) {
  return id.slice(id.lastIndexOf(".") + 1);
}

function options(dropdown) {
  return dropdown.content.flatMap((section) => (section.options ? section.options.options : []));
}

export default class Share extends View {
  init() {
    this.open = false;
    this.choosing = false;
    this.copied = false;
  }

  access(model, k) {
    const trigger = Button.new(model.id)
      .w_full()
      .h(ROW)
      .px(10)
      .flex()
      .items_center()
      .justify_between()
      .rounded(corner(RADIUS))
      .border_1()
      .border_color(k.popupBorder)
      .hover((el) => el.bg(k.hover))
      .on_click((_event, cx) => {
        this.choosing = !this.choosing;
        cx.notify();
      })
      .child(div().text_sm().child(model.summary.text || ""))
      .child(Icon.new(`${model.id}.chevron`, { control: model.id, name: "chevron-down", size: 12, color: k.textMuted }));
    const choices = options(model).map((option) =>
      Button.new(option.id)
        .w_full()
        .h(ROW - 4)
        .px(10)
        .flex()
        .items_center()
        .justify_between()
        .rounded(corner(RADIUS - 2))
        .hover((el) => el.bg(k.hover))
        .on_click((_event, cx) => {
          this.choosing = false;
          this.copied = false;
          cx.notify();
          run("share.access", { scope: scope(option.id) });
        })
        .child(div().text_sm().child(option.label))
        .when(option.selected, (el) =>
          el.child(Icon.new(`${option.id}.check`, { name: "check", size: 12, color: k.textMuted })),
        ),
    );
    return v_flex()
      .gap(2)
      .child(trigger)
      .when(this.choosing, (el) => el.children(choices));
  }

  generate(button, k) {
    return Button.new(button.id)
      .w_full()
      .h(ROW)
      .flex()
      .items_center()
      .justify_center()
      .rounded(corner(RADIUS))
      .bg(k.primary)
      .text_color(k.primaryForeground)
      .disabled(!button.enabled)
      .when(!button.enabled, (el) => el.opacity(0.5))
      .gap(6)
      .when(button.enabled, (el) => el.hover((el) => el.bg(k.primaryHover)).on_click(() => run("share.generate")))
      .when(!button.enabled, (el) => el.child(Spinner.new(`${button.id}.spinner`, { size: 14, color: k.primaryForeground })))
      .child(div().text_sm().child(button.label));
  }

  // The link in a box, cut short at its end, with Copy beside it.
  link(model, k) {
    const field = div()
      .flex_1()
      .min_w(0)
      .h(ROW)
      .px(10)
      .flex()
      .items_center()
      .rounded(corner(RADIUS))
      .border_1()
      .border_color(k.popupBorder)
      .text_xs()
      .text_color(k.textMuted)
      .child(div().truncate().child(model.link));
    const copy = Button.new(model.copy.id)
      .h(ROW)
      .px(12)
      .flex()
      .flex_shrink_0()
      .items_center()
      .gap(4)
      .rounded(corner(RADIUS))
      .bg(k.primary)
      .text_color(k.primaryForeground)
      .hover((el) => el.bg(k.primaryHover))
      .on_click((_event, cx) => {
        this.copied = true;
        cx.notify();
        run("share.copy-link");
      })
      .when(this.copied, (el) => el.child(Icon.new(`${model.copy.id}.check`, { name: "check", size: 14, color: k.primaryForeground })))
      .child(div().text_sm().child(this.copied ? "Copied" : model.copy.label));
    return h_flex().w_full().gap(6).child(field).child(copy);
  }

  // How the publish goes, with a spinner while it runs.
  note(model, k) {
    return h_flex()
      .gap(6)
      .items_center()
      .when(model.busy, (el) => el.child(Spinner.new("share.note.spinner", { size: 12 })))
      .child(div().text_xs().text_color(k.textMuted).child(model.note));
  }

  // Stop sharing, quiet under the rest.
  stop(button, k) {
    const press = Button.new(button.id)
      .h(24)
      .px(6)
      .flex()
      .items_center()
      .rounded(corner(RADIUS - 2))
      .text_xs()
      .text_color(k.textMuted)
      .hover((el) => el.bg(k.hover).text_color(k.text))
      .on_click((_event, cx) => {
        this.copied = false;
        cx.notify();
        run("share.stop");
      })
      .child(button.label);
    return h_flex().child(press);
  }

  content(model, hidden, k) {
    const shows = (piece) => piece != null && !hidden.has(piece.id);
    return v_flex()
      .id("share-popover")
      .w(WIDTH)
      .p(12)
      .gap(8)
      .rounded(corner(RADIUS + 2))
      .bg(k.popup)
      .border_1()
      .border_color(k.popupBorder)
      .shadow_md()
      .text_color(k.text)
      .when(!hidden.has(model.access.id), (el) => el.child(this.access(model.access, k)))
      .when(shows(model.generate), (el) => el.child(this.generate(model.generate, k)))
      .when(model.link != null && shows(model.copy), (el) => el.child(this.link(model, k)))
      .when(model.note != null, (el) => el.child(this.note(model, k)))
      .when(shows(model.stop), (el) => el.child(this.stop(model.stop, k)));
  }

  render() {
    const model = state("panels/share");
    const hidden = new Set((props() || {}).hidden || []);
    const k = colors();
    const trigger = Button.new(model.id)
      .h(24)
      .px(10)
      .flex()
      .items_center()
      .rounded(corner(RADIUS))
      .border_1()
      .border_color(k.popupBorder)
      .text_color(k.text)
      .hover((el) => el.bg(k.hover))
      .child(div().text_xs().child("Share"));
    return Popover.new("share-surface")
      .anchor("top_right")
      .open(this.open)
      .on_open_change((open, cx) => {
        this.open = open;
        this.choosing = false;
        this.copied = false;
        cx.notify();
      })
      .trigger(trigger)
      .content(this.content(model, hidden, k));
  }
}
