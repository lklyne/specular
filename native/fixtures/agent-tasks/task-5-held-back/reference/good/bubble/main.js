// Reference solution for the evaluator's self-test. Not shown to a solver.
import { View, div } from "gpui-kit";
import { state, run } from "specular";

const LEFT = "M0,0 L100,0 L100,75 L35,75 L10,100 L15,75 L0,75 Z";
const RIGHT = "M0,0 L100,0 L100,75 L85,75 L90,100 L65,75 L0,75 Z";

let lastCall = null;

export default class Bubble extends View {
  render() {
    const call = state("call");
    const number = call ? call.number : 0;
    if (lastCall !== null && number > lastCall && call.command === "bubble/flip") {
      const items = state("canvas/items") || [];
      const given = (call.args && call.args.ids) || (state("selection") || {}).ids || [];
      const bubbles = items.filter((i) => given.includes(i.id) && i.kind === "shape"
        && i.custom && i.custom.shape === "bubble/bubble");
      if (bubbles.length) {
        const side = bubbles[0].custom.params.side === "right" ? "left" : "right";
        run("shape.set", { ids: bubbles.map((b) => b.id), params: { side },
          path: side === "right" ? RIGHT : LEFT });
      }
    }
    lastCall = number;
    return div();
  }
}
