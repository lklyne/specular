// @ts-check
// What the app publishes for the document `typed_document` builds in
// tests/shipped.rs, after `edit.select` with the arguments below. `tsc -p
// tests/types` checks it against specular.d.ts, and the Rust test checks it
// against the app, so the declarations and the app cannot drift apart
// unseen. Everything between `const payloads = ` and the closing `};` is
// JSON: the Rust test parses it.
import { state } from "specular";

/**
 * @type {{
 *   "canvas/items": import("specular").CanvasItem[],
 *   "selection": import("specular").Selection,
 *   "edit.select": import("specular").CommandArgs["edit.select"],
 * }}
 */
const payloads = {
  "canvas/items": [
    { "id": "p1", "kind": "page", "label": "Home", "parent": null, "url": "https://example.com/p1" },
    { "id": "s1", "kind": "text", "label": null, "parent": null, "text": "Ship it" },
    { "id": "r1", "kind": "shape", "label": null, "parent": null, "shape": "rectangle", "text": "Box", "custom": null },
    { "id": "c1", "kind": "shape", "label": null, "parent": null, "shape": "custom", "text": "",
      "custom": { "shape": "star/star", "params": { "points": 5 } } },
    { "id": "m1", "kind": "mod", "label": null, "parent": null, "mod": "feed" },
    { "id": "f1", "kind": "file", "label": null, "parent": null },
    { "id": "d1", "kind": "drawing", "label": null, "parent": null },
    { "id": "g1", "kind": "group", "label": null, "parent": null },
    { "id": "t1", "kind": "text", "label": null, "parent": "g1", "text": "t1" }
  ],
  "selection": { "ids": ["p1", "r1"], "edges": ["e1"] },
  "edit.select": { "ids": ["p1", "r1"], "edges": ["e1"] }
};

// The fixture's values are what the typed keys answer.
/** @type {typeof payloads["canvas/items"]} */
const items = state("canvas/items");
/** @type {typeof payloads["selection"]} */
const selection = state("selection");

export default { payloads, items, selection };
