// @ts-check
// What the typed payloads in specular.d.ts accept and refuse, written as a
// mod writes them. Each `@ts-expect-error` line must be an error: tsc fails
// on one that is not, so the check proves both directions.
import { commands, run, setShared, shared, state } from "specular";

// A page item narrows to one with a URL.
const items = state("canvas/items") || [];
const pages = items.filter((item) => item.kind === "page").length;
for (const item of items) {
  if (item.kind === "page") {
    item.url.toLowerCase();
  }
  if (item.kind === "shape" && item.custom) {
    item.custom.params.points;
  }
  // @ts-expect-error an item not narrowed to a page has no `url`
  item.url;
  // @ts-expect-error a field no item has
  item.position;
}

// A valid selection.
const selection = state("selection") || { ids: [], edges: [] };
const picked = selection.ids.length + selection.edges.length;
run("edit.select", { ids: ["p1"], edges: ["e1"] });
run("edit.select", { ids: selection.ids });
run("edit.select", {});

// @ts-expect-error `ids` is a list, not one id
run("edit.select", { ids: "p1" });
// @ts-expect-error ids are strings
run("edit.select", { ids: [1] });
// @ts-expect-error the key is `ids`
run("edit.select", { id: "p1" });
// @ts-expect-error a selection's ids are strings
selection.ids.push(1);

// Untyped keys and commands are as before.
state("theme").anything;
const thread = state(`chat/thread/${String(pages)}`);
thread.messages;
run("edit.undo");
run("star/points", { ids: ["c1"] });
for (const command of commands()) {
  if (command.enabled) run(command.name, { any: picked });
}
// @ts-expect-error no such key
state("canvas/item");
// @ts-expect-error no such command
run("edit.selectt");

// A key reads null until the app first publishes it: a read that does not
// guard fails under strictNullChecks.
// @ts-expect-error `canvas/items` may be null
state("canvas/items").length;
// @ts-expect-error `selection` may be null
state("selection").ids;

// A command with no arguments takes none, or an object; never a bare value.
run("edit.select");
// @ts-expect-error arguments are an object
run("edit.nudge", 5);

// A thread's key is built at run time; a near miss of its prefix is no key.
const id = String(picked);
state(`chat/thread/${id}`);
// @ts-expect-error `chat/threads` takes no id
state(`chat/threads/${id}`);

// A mod's own command is `<mod>/<command>`; a mod's own value is shared
// under a name of its choosing.
run("feed/shuffle", { ids: [] });
// @ts-expect-error a mod's command names its mod
run("shuffle");
setShared("mine/open", true);
shared("mine/open");
