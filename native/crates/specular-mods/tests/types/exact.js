// @ts-check
// The typed declarations in specular.d.ts, each pinned to its exact shape.
// check.js shows what a mod may write; these fail when a declaration is
// loosened in a way that still accepts it: a field made `any` or optional,
// or a type widened.

/** @template {true} T @typedef {import("./assert").Expect<T>} Expect */
/** @template A, B @typedef {import("./assert").Equal<A, B>} Equal */
/** @typedef {import("specular").CanvasItem} CanvasItem */
/** @typedef {import("specular").Selection} Selection */
/** @typedef {{ id: string; label: string | null; parent: string | null }} Base */

/** @typedef {Expect<Equal<import("specular").CanvasItemBase, Base>>} BaseIsExact */
/** @typedef {Expect<Equal<Omit<import("specular").PageItem, keyof Base>, { kind: "page"; url: string }>>} PageIsExact */
/** @typedef {Expect<Equal<Omit<import("specular").TextItem, keyof Base>, { kind: "text"; text: string }>>} TextIsExact */
/**
 * @typedef {Expect<Equal<Omit<import("specular").ShapeItem, keyof Base>, {
 *   kind: "shape";
 *   shape: "rectangle" | "rounded" | "ellipse" | "diamond" | "triangle" | "hexagon" | "pill" | "parallelogram" | "chevron" | "cylinder" | "custom";
 *   text: string;
 *   custom: { shape: `${string}/${string}`; params: Record<string, any> } | null;
 * }>>} ShapeIsExact
 */
/** @typedef {Expect<Equal<Omit<import("specular").ModItem, keyof Base>, { kind: "mod"; mod: string }>>} ModIsExact */
/** @typedef {Expect<Equal<Omit<import("specular").PlainItem, keyof Base>, { kind: "file" | "group" | "drawing" }>>} PlainIsExact */
/** @typedef {Expect<Equal<CanvasItem["kind"], "page" | "text" | "shape" | "mod" | "file" | "group" | "drawing">>} KindsAreExact */
/** @typedef {Expect<Equal<Selection, { ids: string[]; edges: string[] }>>} SelectionIsExact */
/** @typedef {Expect<Equal<import("specular").StateValues, { "canvas/items": CanvasItem[] | null; "selection": Selection | null }>>} StateIsExact */
/** @typedef {Expect<Equal<import("specular").CommandArgs, { "edit.select": { ids?: string[]; edges?: string[] } }>>} ArgsAreExact */

export {};
