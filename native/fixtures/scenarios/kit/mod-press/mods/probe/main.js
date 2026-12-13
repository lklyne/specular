// Three buttons no panel model has, each marked with `control`, for
// `kit/mod-press.txt`: `control.press` clicks them where they are drawn.
//   probe.go       arms the sticky tool.
//   probe.shell    tries the window's own command `app.settings`, which a
//                  click `control.press` delivered may not run: text when
//                  it is refused, draw when it ran.
//   probe.missing  presses a name nothing has: comment when it is refused,
//                  shape when it was taken.
import { View } from "gpui-kit";
import { h_flex, Button } from "gpui-base";
import { run, Icon } from "specular";

function refused(name, args) {
  try {
    run(name, args);
    return false;
  } catch (_) {
    return true;
  }
}

function button(id, onClick) {
  return Button.new(id)
    .size(20)
    .on_click(onClick)
    .child(Icon.new(`${id}.glyph`, { control: id, name: "plus", size: 14 }));
}

export default class Probe extends View {
  render() {
    return h_flex()
      .id("probe")
      .size_full()
      .gap(8)
      .items_center()
      .child(button("probe.go", () => run("tool.set", { tool: "sticky" })))
      .child(
        button("probe.shell", () => {
          const tool = refused("app.settings") ? "text" : "draw";
          run("tool.set", { tool });
        }),
      )
      .child(
        button("probe.missing", () => {
          const tool = refused("control.press", { id: "probe.nothing" }) ? "comment" : "shape";
          run("tool.set", { tool });
        }),
      );
  }
}
