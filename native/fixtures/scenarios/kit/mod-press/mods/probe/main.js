// Buttons no panel model has, each marked with `control`, for
// `kit/mod-press.txt`: `control.press` clicks them where they are drawn.
// Each handler checks why a command was refused, not only that it was:
// any other error sets the shape tool.
//   probe.go       arms the sticky tool.
//   probe.shell    tries the window's own command `app.settings`, which a
//                  click `control.press` delivered may not run: text when
//                  it is refused for that, draw when it ran.
//   probe.missing  presses a name nothing has: comment when it is refused
//                  as unknown, page when it was taken.
//   probe.self     presses its own name, a mark: a mod's press never has
//                  a mark clicked, so document when it is refused for that.
//   probe.hover    sits in a box whose hover callback, as the pointer GPUI
//                  was handed moves back out, tries `app.settings`: page
//                  when it is refused for the click, draw when it ran.
import { View, div } from "gpui-kit";
import { h_flex, Button } from "gpui-base";
import { run, Icon } from "specular";

// "ran", "refused" when the error says `why`, else "other".
function outcome(name, args, why) {
  try {
    run(name, args);
    return "ran";
  } catch (error) {
    return String(error).includes(why) ? "refused" : "other";
  }
}

// The tool `outcome` asks for: `refused` and `ran` name one each.
function pick(result, refused, ran) {
  run("tool.set", { tool: result === "refused" ? refused : result === "ran" ? ran : "shape" });
}

const WINDOW_OWN = "is the window's own command and is not run from a click";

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
      .child(button("probe.shell", () => pick(outcome("app.settings", undefined, WINDOW_OWN), "text", "draw")))
      .child(
        button("probe.missing", () =>
          pick(outcome("control.press", { id: "probe.nothing" }, "no control `probe.nothing` is shown"), "comment", "page"),
        ),
      )
      .child(
        button("probe.self", () =>
          pick(outcome("control.press", { id: "probe.self" }, "reaches the panels' controls only"), "document", "draw"),
        ),
      )
      .child(
        div()
          .id("probe.hover.box")
          .on_hover((hovered) => {
            if (!hovered) pick(outcome("app.settings", undefined, WINDOW_OWN), "page", "draw");
          })
          .child(button("probe.hover", () => {})),
      );
  }
}
