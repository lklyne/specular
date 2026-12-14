# Issue 483 run record

## Step 1: scenario runner

Base: `db40c76d` (rust-native). Machine: Apple Silicon Mac with a Metal adapter.

Commands, from `native/`:

```sh
SCENARIO=__no_such_scenario__ cargo test -p specular-shell --test scenarios -- --nocapture
SCENARIO=sidebar cargo test -p specular-shell --test scenarios -- --nocapture
```

### Before

`tests/scenarios.rs` asked for the GPU first and returned `Ok` on
`CompositorError::NoAdapter` after one `eprintln!`, so an adapterless
machine passed with nothing run. The filter was applied after that, and an
empty queue passed too.

Unmatched filter, exit 0, no script run:

```
running 1 test
test every_headless_scenario_passes ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
```

`sidebar`, exit 0:

```
running 1 test
pass sidebar-rows
pass sidebar
test every_headless_scenario_passes ... ok
test result: ok. 1 passed; 0 failed; ...; finished in 1.18s
```

### After

Unmatched filter, exit 101, before any GPU call:

```
thread 'every_headless_scenario_passes' panicked at crates/specular-shell/tests/scenarios.rs:153:23:
SCENARIO=__no_such_scenario__ matches none of the 64 scenarios in fixtures/scenarios/
the names: ls fixtures/scenarios/*.txt; SCENARIO=<part of a name> cargo test -p specular-shell --test scenarios -- --nocapture
test result: FAILED. 1 passed; 1 failed; ...
```

`sidebar`, exit 0:

```
selected 2: sidebar-rows sidebar
pass sidebar-rows
pass sidebar
scenarios: 64 discovered, 2 selected, 2 attempted, 2 passed, 0 failed, 0 skipped
skipped steps: 0
test result: ok. 2 passed; 0 failed; ...
```

Full run (`cargo test -p specular-shell --test scenarios`):
`scenarios: 64 discovered, 64 selected, 64 attempted, 64 passed, 0 failed, 0 skipped`,
`skipped steps: 0`. No committed script has a window-only step.

A wrong `expect` (temporary script `zz-wrong-expect.txt`, deleted after):

```
FAIL zz-wrong-expect: line 4: `expect count sticky 7`: sticky entities is 1, expected 7
scenarios: 65 discovered, 1 selected, 1 attempted, 0 passed, 1 failed, 0 skipped
rerun: SCENARIO=zz-wrong-expect cargo test -p specular-shell --test scenarios -- --nocapture  (output in .../native/target/tmp/scenarios/zz-wrong-expect)
```

The no-adapter paths are checked with no GPU by
`selection_and_a_missing_adapter_decide_the_run_before_any_script`
(same file). Its rows: an unmatched filter fails without asking for the
adapter (the adapter closure panics if called); an empty folder fails;
no adapter with `SCENARIOS_REQUIRED` fails; no adapter without it gives

```
scenarios: 3 discovered, 2 selected, 0 attempted, 0 passed, 0 failed, 2 skipped
SKIPPED: 2 selected scripts not attempted, no GPU adapter (none found); SCENARIOS_REQUIRED=1 makes this a failure
skipped steps: 0
```

`fixtures/scenarios/run.sh __no_such_scenario__` already failed
(`FAIL __no_such_scenario__ ... No such file or directory`, exit 1), and
its headless binary errors with no adapter, so it was left alone.

### Decisions

- `SCENARIOS_REQUIRED=1` makes a missing adapter a failure. Without it the
  run attempts nothing and prints the `SKIPPED:` line. Local runs keep
  working on machines without a GPU, and the unrun work shows in the output.
- CI's `cargo test --workspace` step sets `SCENARIOS_REQUIRED=1`. The
  `macos-latest` test job has an adapter: in run 49008564879 (job
  150741913300) `every_headless_scenario_passes` took 17.55 s, against
  0.00 s for a no-adapter skip.
- Skipped steps have one reason the runner can produce, window-only
  (`Step::window_only`). They are counted by step word.
- `Report` and `run_scenario` are unchanged. The error already names the
  first failing step (`line N: \`step\``), since a run stops there.

## Step 1: CPU lane (not done)

Not done: a headless run cannot hold its runtime without a wgpu device,
and Document layout is measured only by drawing.

What a headless run needs the GPU for:

- `ShellWindow` (`specular-shell/src/app/runtime/window.rs`) requires
  `compositor() -> &Compositor`, and `Compositor::new` takes a
  `wgpu::Device` and `Queue`. `HeadlessWindow::new`
  (`src/headless/window.rs`) builds one from `GpuContext::headless()`.
- Text measure: `Runtime::attach_window` installs
  `window.compositor().text_measure()`, a `GlyphMeasure` sharing the scene
  pass's `Fonts`. That shaping is CPU-only (cosmic-text), and
  `GlyphMeasure::new()` exists without a device.
- Document rows: `Event::NoteLayouts` comes from
  `Compositor::column_measures()`, filled by the scene pass's `TextSystem`
  (`specular-compositor/src/scene_pass/text.rs`) during `render_scene`.
  `TextSystem::new` builds a glyphon `Cache`/`TextAtlas` on the device.
  `Headless::frame_for_documents` draws a frame to get these heights. So
  the scripts with Documents (`document-editing`, `document-files`,
  `text-editing`, `item-view`, ...) depend on the GPU pass for state, not
  only for pixels.
- Images: `Compositor::image_spec` reads `device.limits()`; uploads and
  page frames (`handle_page_event`) go into the compositor.

A window with no compositor would skip these. The rows of a Document would
then be unmeasured and the run would diverge from the GPU lane. That is a
dummy measurement, which the issue rules out.

Smallest designs that would work:

1. A software adapter, with no code change. wgpu takes a CPU Vulkan adapter
   (Mesa lavapipe/llvmpipe) when that is the only one. An `ubuntu-latest`
   job with `mesa-vulkan-drivers` installed would run this same test with
   `SCENARIOS_REQUIRED=1`, on the same measure and draw path. Not checked
   here: whether `specular-shell` builds on Linux. Its macOS crates are
   behind `cfg(target_os = "macos")`, but nothing builds it on Linux today.
2. A CPU window. Split the scene pass's shaping and column measuring out of
   `TextSystem` into a device-free `TextLayout` in `specular-compositor`.
   The GPU pass and a CPU `ShellWindow` would both call it. Then make
   `ShellWindow::compositor` optional, with a `measures()` accessor the
   runtime reads in `attach_window`, `report_note_layouts` and
   `image_run`. Steps that read pixels (`snapshot`, `capture`) would be
   skipped with a reason. This touches compositor internals and the
   runtime's window seam, well over 300 lines, and needs its own review.

1c (CPU lane, save/state comparison, negative test on that lane) and the
"unavailable suites recorded" half of 1d stay open. The capable-hardware
suites (pixels, real window, IME, browser) are unchanged: `--kit`,
`--cef` and the GPU-readback tests still need a Mac with a display, and
the no-adapter `SKIPPED:` line records the headless suite as not run.

## Step 3: typed contracts

Scope: section 3's first two checkboxes, for `canvas/items`, `selection`
and `edit.select`. Types only; no runtime change.

### What checks a mod's types at authoring time

The tool that checks a mod's payload types at authoring time is the
TypeScript checker (the editor's language service, or `tsc`), invoked as
`tsc -p jsconfig.json` in the mod's folder, or by any editor that opens it.

- gpui-shell 0.11.0 (`src/typings.rs`) writes `jsconfig.json` once into a
  mod folder that has no `jsconfig.json`/`tsconfig.json`: `checkJs: true`,
  `strict: true`, `strictNullChecks: false`, `moduleResolution: bundler`,
  `lib: ["ES2022"]`, `noEmit`. No `include`, so it covers the folder.
- It rewrites `gpui-kit.d.ts` on every load. That file holds a
  `declare module "specular" { .. }` block: `specular.d.ts`, re-indented,
  registered through `HostModule::declarations` (`specular-mods/src/host.rs`).
  `import { state } from "specular"` resolves to that ambient module.
- gpui-shell's `HostModule::validate` only checks that the `export function`
  and `export const` names match what is registered. It reads no types.
- `specular mod check` (`specular-mods/src/check.rs`) loads and renders the
  mod against a state fixture. It does no type checking.

The repo check lives in `native/crates/specular-mods/tests/types/`. Its
`jsconfig.json` uses the same compilerOptions and maps `specular` to the
checked-in `specular.d.ts` through `paths`, not the ambient block.
`check.js` and `payloads.js` also pass with the host's exact jsconfig
against a real installed `gpui-kit.d.ts` that has the new block swapped in
(checked once by hand, exit 0).

### Approach

- Derive from Rust: the projections build `serde_json::Value` by hand with
  `json!` (`state/panels.rs`), and the args are parsed by hand
  (`commands/args.rs`). There is no schema or derive to generate from, so
  this means a new build step plus Rust-side type annotations for three types.
- Hand-written declarations with executable fixtures: about 70 lines of d.ts,
  one JS fixture checked by both tsc and a Rust test, and one JS file of
  accept/refuse cases.
- Chosen: hand-written. It is smaller and reuses the checker mod authors
  already have. Drift is caught by the shared fixture, not by generation.

### Declarations (`specular.d.ts`)

- `state<K extends StateKey>(key: K): K extends keyof StateValues ?
  StateValues[K] : any`, with `StateValues` = `"canvas/items": CanvasItem[]
  | null` and `"selection": Selection | null`. Any other key, a
  `chat/thread/${string}` key or a `StateKey` variable reads as `any`.
- `run<N extends CommandName>(name: N, args?: N extends keyof CommandArgs ?
  CommandArgs[N] : object)`, with `CommandArgs["edit.select"] = { ids?:
  string[]; edges?: string[] }`. Overloads were rejected: a wrong
  `edit.select` payload falls through to the `(CommandName, object)`
  overload and passes.
- `CanvasItem = PageItem | TextItem | ShapeItem | ModItem | PlainItem`, a
  closed union on `kind`. I tested a fallback member (`kind: string & {}`):
  it breaks narrowing (`Property 'url' does not exist on type 'A'`), so the
  union stays closed. A new kind is a d.ts change, and the doc tells mods to
  give a `switch` a default branch.
- Header: `api` 1.4 corrected to 1.15, plus one line saying the typed
  payloads describe what the app already sends and need no newer `api`.

### Drift table (before this step)

| Place | `canvas/items` | `selection` | `edit.select` |
|---|---|---|---|
| CommandSpec (`commands/edit.rs`) | n/a | n/a | args `{ids?: [entity id], edges?: [edge id]}`; "ids that name nothing are dropped"; `enabled: idle`. Checked by `specular-mods/tests/shipped.rs` `the_edit_select_help_names_the_keys_its_parser_reads`: the args text names the keys `payloads.js` types, and the parser refuses a bad value under each |
| Parser (`commands/args.rs` `items`/`texts`) | n/a | n/a | absent or null gives `[]`; a non-list, or a list with a non-string, is refused ("`ids` is a list of ids"); other keys are ignored |
| Projection (`state/panels.rs`) | `{id, kind, label: string\|null, parent: string\|null}` plus a page's `url`, a text's `text`, a shape's `shape`/`text`/`custom`, a mod item's `mod`; file, group and drawing add nothing; a sticky is `"text"` | `{ids, edges}`, always both arrays | `drop_dangling` removes ids that name nothing |
| Host (`host.rs`) | `null` until first published | same | `run` returns `{ok: true, name}` when accepted; throws on unknown, bad args or disabled |
| CLI | `specular state canvas/items` is `state_key`, same shape | `specular state selection` same shape; `specular selection` is `GET /selection`, a different shape (`selectedEntityIds`/`selectedEdgeIds`/`selectedGroupId`). Checked by `specular-api/tests/api/verbs.rs` `select_then_read_the_selection`: both shapes, and the same ids and edges in each | `specular run edit.select '{..}'` goes through `run_named`; `cli/cases.py` covers it |
| Installed examples | `star/main.js` reads `item.custom` without narrowing | `status/main.js` guards with `\|\| {ids: [], edges: []}`; `dock` stringifies it | no shipped mod calls it |
| SKILL.md (cli, `resources/`, `.claude/`) | not stated | only the `specular selection` row | not stated |
| `specular.d.ts` | `any`; doc did not list file/group/drawing or the null label/parent; header said `api` 1.4 | `any` | `object` |
| `mods/README.md` | matches, loosely | `{ids, edges}` | matches the spec |
| `tests/shipped.rs` | name only | name only | name only |

Fixed in the docs: the d.ts header version, the d.ts `canvas/items` kinds
and nulls, the d.ts and guide wording on accepted vs completed, and the
note that `{id}` is ignored and so clears the selection.

Runtime disagreements, left alone:
- `specular selection` and the `selection` key answer different shapes.
- `edit.select {id: "p1"}`, or no args, clears the selection instead of
  being refused.
- `canvas/items` does not tell a sticky from plain text.
- Out of scope, seen in passing: the guide's `item.add` line says `x` and
  `y` are required; the d.ts and the spec say they are optional.

### Commands and outputs

From `native/`:

```
$ npx -p typescript@5.8.3 tsc -p crates/specular-mods/tests/types/jsconfig.json
(no output, exit 0)
$ cargo test -p specular-mods --test shipped
test the_typed_payloads_are_what_the_app_publishes ... ok
test result: ok. 5 passed; 0 failed
```

Declarations deliberately broken, then restored:

```
# `edit.select` ids loosened to `any`
check.js(30,1): error TS2578: Unused '@ts-expect-error' directive.
check.js(32,1): error TS2578: Unused '@ts-expect-error' directive.
# `url` removed from PageItem
check.js(12,10): error TS2339: Property 'url' does not exist on type 'PageItem'.
payloads.js(19,68): error TS2353: Object literal may only specify known properties, and '"url"' does not exist in type 'PageItem'.
# `state` back to `(key: StateKey): any`
check.js(17,3): error TS2578: Unused '@ts-expect-error' directive.   (item.url)
check.js(36,1): error TS2578: Unused '@ts-expect-error' directive.   (selection.ids.push(1))
```

Fixture deliberately mismatched, then restored:

```
# runtime-only mismatch: page url p1 -> p2 (tsc still passes)
panicked at crates/specular-mods/tests/shipped.rs:98:9:
assertion `left == right` failed: `canvas/items` drifted from tests/types/payloads.js
# page without url
payloads.js(19,5): error TS2322: ... Property 'url' is missing ... but required in type 'PageItem'.
# an extra field the d.ts does not have ("style" on a text)
payloads.js(20,85): error TS2353: Object literal may only specify known properties, and '"style"' does not exist in type 'TextItem'.
# an unknown kind
payloads.js(26,19): error TS2322: Type '"sketch"' is not assignable to type '"page" | "text" | "shape" | "mod" | "file" | "group" | "drawing"'.
```

With `--strictNullChecks` on, `payloads.js` fails on `state("canvas/items")`
and `state("selection")` (`Type 'CanvasItem[] | null' is not assignable`).
The null is in the declarations, but the host's jsconfig does not enforce it.

### What enforces what

- tsc, on `check.js`: a page narrowed by `kind` has `url`, and an item that
  is not narrowed has no `url`. A valid `edit.select` passes. `{ids: "p1"}`,
  `{ids: [1]}`, `{id: "p1"}`, a misspelled key and a misspelled command
  fail. Untyped keys, template thread keys, no-arg commands, `<mod>/<cmd>`
  commands and a `CommandName` variable still pass.
- tsc, on `payloads.js`: the fixture fits the declarations exactly. A
  missing field, an extra field, an unknown kind or a wrong literal fails
  (excess-property checks apply to the annotated literal).
- Rust, `the_typed_payloads_are_what_the_app_publishes`: the app's
  `canvas/items` and `selection` (through `state_key`, the function behind
  the mod host's published keys) equal the fixture after `edit.select` runs
  the fixture's args through `run_named`. It also pins what the runtime
  does with the refused payloads: `{ids: "p1"}` and `{ids: [1]}` are refused
  with "`ids` is a list of ids"; `{id: "p1"}` and `{ids: ["nothing"]}` are
  accepted and leave the selection empty.
- CI: a new `mod-types` job in `.github/workflows/native.yml` (ubuntu,
  Node 22) runs the tsc command. Before this, no workflow ran a TypeScript
  check under `native/`; the helper's `typecheck` is not in CI.

### Third checkbox

- Plain JavaScript: unchanged. The checks are `// @ts-check` JS files.
- Runtime validation: unchanged. The Rust test pins the parser's refusals.
- Nullability: `| null` in `StateValues`. It is not enforced under the
  host's `strictNullChecks: false`, and the docs say so.
- No-argument commands: `args` stays optional (`run("edit.undo")` in `check.js`).
- Dynamic keys: `chat/thread/${string}` reads `any` (in `check.js`).
- Extensions: a value with extra fields is still assignable to the
  declared types, so a later field does not break a mod. Reading a field
  the d.ts lacks is an authoring error, and the fixture's excess-property
  check catches the projection gaining one.
- Disabled actions: the `run` doc names `commands()[].enabled`; `run`
  throws "cannot run now".
- Older supported versions: types only. A mod with a lower `api` in
  `mod.json` loads as before; only its editor sees new types.
- Accepted vs completed: the `run` doc and the guide say `{ok: true}` means
  accepted, that the effect lands after the call returns, and to read
  `selection` afterwards.
- Breaking changes: I ran tsc with the host's options over the shipped
  `star`, `status` and `dock` mods, old d.ts against new. They already had
  57 lines of errors (mostly implicit `any`). The new d.ts adds one kind of
  error: `star/main.js(32,72)` and `(33,35)`, "Property 'custom' does not
  exist on type 'CanvasItem'", from reading `item.custom` without narrowing.
  A third-party mod that reads a kind-specific field without checking
  `kind` gets the same authoring error (fix: `item.kind === "shape" &&
  item.custom`). Runtime is unaffected. `star/main.js` is not changed in
  this step. It stops applying if the union is widened, which would give up
  narrowing.
- Trust defaults: untouched. No grant, host function or command changed.

### Not enforced

- Null under the host's jsconfig (`strictNullChecks: false`).
- Payloads other than these three contracts are still `any`/`object`.
- tsc does not check that the CommandSpec `args` string matches
  `CommandArgs`. The Rust test covers `edit.select` only through behaviour.
- The repo check resolves `specular` through `paths`, not the ambient block
  in `gpui-kit.d.ts`. The two were compared once by hand, not in CI.

## Step 4: duplication and boundaries

### 4a. Shape label bounds

Before: two identical tables of the label box, as percentages of the
shape's rect.

- Drawing and clipping: `specular-scene/src/view/shape_path.rs`
  `label_box` (f32, the scene's `Rect`), used by `view/shape.rs` for the
  label's clip and the editing selection and caret clips.
- Editing: `specular-interact/src/edit/frame.rs` `label_box` (f64, the
  document's `Rect`), used by `label_frame`, the `TextFrame` the editor
  lays the label out in (`App::text_frame`). The scene sets the drawn run in
  that frame too.
- Diamond (25,25,50,50), triangle (20,48,60,42), chevron (5,15,60,70),
  cylinder (8,28,84,58); every other kind and custom (mod) shapes use the
  whole rect. A custom shape's outline (`specular-doc/src/custom_shape.rs`)
  carries no label box of its own; it takes the `ShapeKind::Custom` arm in
  both tables. Drawing and editing agreed for every kind; no disagreement
  to record.

Pin: `specular-scene/tests/shape_label.rs`,
`a_shape_label_is_drawn_and_edited_in_the_same_box`, one row each for
diamond, triangle, chevron, cylinder, rectangle, ellipse and a custom
shape. It reads the drawn label's clip from `view` and the editor's frame
from `App::text_frame` (padding 12 by 8 put back), asserts they match and
that both are the named percentages. It passed at the old code. Changing
the scene's diamond to 26 made it fail with `Diamond: drawn [26.0, 25.0,
50.0, 50.0], edited [25.0, 25.0, 50.0, 50.0]` (reverted).

Owner: `ShapeKind::label_box() -> Option<(x, y, w, h)>` in
`specular-doc/src/kinds.rs`, beside the enum. Doc is the lowest crate both
callers depend on (scene depends on interact, so interact cannot use the
scene's), and the box is a fact of the shape kind, like the kind itself.
It returns percentages, not a rect: the scene works in f32 and the editor in
f64, and each keeps its own arithmetic, so no value moves by a rounding.
Both duplicate tables are gone.

Visual pin: `cargo run -p specular-shell -- --snapshot <png>
fixtures/kitchen-sink.canvas` before and after: `cmp` reports the two PNGs
byte-identical. kitchen-sink has every built-in kind with a label (diamond
4, triangle 3, chevron 3, cylinder 3, ...) but no custom shape, so the
custom row is pinned only by the test.

Gate: `cargo fmt --all --check` clean; `cargo clippy -p specular-doc -p
specular-scene -p specular-interact --all-targets -- -D warnings` clean;
`cargo test -p specular-doc -p specular-scene -p specular-interact`: 145
passed, 0 failed.

### 4b. Resize ledger

Before (characterized from the code):

- `SPECULAR_RESIZE_TRACE=<path>` turned it on: `specular_core::ledger::init_from_env`
  read the variable and kept the path; `ledger::flush` wrote the ring with
  `std::fs::write` and printed `specular: writing the resize ledger to
  <path>: <error>` on failure. That was the only file write and env read in
  `specular-core/src/ledger.rs`.
- Only the Kit window starts and writes it: `kit/resize_trace.rs` `start`
  (from `kit/main.rs`), `flush` from `kit/shell.rs` `finish` and from
  `kit/debug_input.rs` after a script ends or a step fails. Headless
  `--snapshot`/`--script` never turn it on. `specular-cef`,
  `specular-compositor` and the Kit record entries; they never read the
  variable or write the file.
- Format: JSON lines, one entry a line, oldest first, `{"t":<us since
  start>,"e":"<kind>",...}` with kinds `live.begin`, `live.end`,
  `win.size`, `slot`, `ask`, `cef.view_rect`, `cef.paint`, `cef.drop`,
  `pump`, `tick`, `frame`, `import`, `loop`, `step`
  (`specular-core/src/ledger/json.rs`).
- Reader: `specular-bench resize-report <ledger.jsonl>...`
  (`specular-bench/src/resize_report.rs`), run by
  `fixtures/scenarios/resize/run.sh`, which sets the variable per run.

After: core keeps the collector (`ledger::start()`, the record calls, and
`ledger::text() -> Option<String>`) with no `std::env` or `std::fs`. The
shell's `kit/resize_trace.rs` owns `TRACE_ENV`, reads it in `start`, keeps
the path, and `resize_trace::flush` writes `ledger::text()` with the same
error line. Variable name, path and bytes are unchanged.

Proof: `specular-core/tests/ledger.rs`,
`the_ledger_writes_one_json_line_an_entry`, records one entry of every kind
and compares the text, times zeroed, byte for byte. Its expected text was
captured from the old code first (the test's first form set the variable,
called `init_from_env`, `flush`, and read the file) and the new test
compares against those same bytes. `cargo run -p specular-bench --
resize-report` on the captured file parses it and prints a row.

Unverified: a real ledger from a window run. Only the Kit window starts the
ledger, page entries need CEF, and this step does not start the app. The
command a person would run, with a release CEF bundle and
`specular-bench` built: `fixtures/scenarios/resize/run.sh after-483` (or
`SPECULAR_RESIZE_TRACE=/tmp/l.jsonl` on the bundle's inner binary with a
script), then compare its `resize-report` row with one from before.

Gate: fmt clean; `cargo clippy -p specular-core -p specular-shell
--all-targets -- -D warnings` clean; `cargo test -p specular-core -p
specular-shell`: 47 passed, 0 failed, 2 ignored.

### 4b. Legacy API routes

Classified, nothing removed. The router is one `match` in `Api::route`
(`specular-api/src/lib.rs`) that falls through to `unported.rs` (the 501
rows and the two stubbed heartbeats). There is no route table, so the test
reads the arms from the source rather than restructuring the router.

- Data: `specular-api/tests/api/routes.txt`, one block per arm: the
  pattern as written, `origin` (electron, from `bc5253fa:src/main/routes/`,
  or native), `consumers` (found by search in the CLI, `cases.py`,
  `fixtures/scenarios/cef/`, the shell, the page bridge, the skills,
  `native/helper`, the mods and the web viewer), `replacement`, `retire`.
- Check: `specular-api/tests/api/routes.rs`,
  `every_route_says_who_calls_it_and_when_it_can_go`. It fails when an arm
  has no block, when a block names no arm, when an arm's pattern spans
  lines (so a reformatted arm cannot slip past), or when a field is missing
  or empty. Renaming the `(Get, ["mods"])` block made it fail with `routes
  with no block in routes.txt: ["(Get, [\"mods\"])"]` (reverted).
- Limit: completeness rests on reading the source. An arm added to another
  `match` (for example inside a handler, as `act::select` does for its
  verbs) is covered only by its family's row.

Summary of 59 arms: 47 from the Electron app, 12 native. 36 are current and
"not planned" for retirement (or "never", `/health`). 18 have no consumer in
this repo: `edges/create`, `groups/create`, `groups/reorder-child`,
`stack-order/*`, `pages/snapshot`, `pages/agent-snapshot`,
`pages/<id>/back|forward|reload`, `annotations/fix`, `DELETE
annotations/<id>`, `mcp/session/close`, `GET session/presence`,
`mcp/session/ping`, and the six 501 families. Callers outside the repo
(installed older CLIs, people's scripts, the Electron MCP tools) are unknown,
so 20 rows say "unknown externally" rather than dead. Four more are
called only by test fixtures and have a replacement: `selection/<verb>`
and `history/<verb>` (`cases.py`; `POST /run` `edit.select`,
`edit.undo`/`edit.redo`), `pages/screenshot` and
`pages/screenshot-composite` (`cef/cli-pages.sh`; the browse `screenshot`
and `shot`). `selection/arrange` has a real caller (CLI `arrange`) and
`arrange.lay-out` as a possible replacement.

Gate: fmt clean; `cargo clippy -p specular-api --all-targets -- -D
warnings` clean; `cargo test -p specular-api`: 51 passed, 0 failed.

### 4c. Crate edges

`cargo metadata --format-version 1 --no-deps`, edges between workspace
crates. No crate has a build dependency.

| Crate | Normal | Target-specific normal | Dev |
|---|---|---|---|
| core, doc, agent | none | none | none |
| sync | doc | none | testkit |
| interact | agent, core, doc, sync | none | testkit |
| scene | core, doc, interact | none | testkit |
| api | core, doc, interact | none | testkit |
| compositor | core, scene | none | doc, interact |
| cef | core (`cef` optional, feature `cef`) | none | none |
| cef-helper | none (`cef` optional, feature `cef`, its only dependency) | none | none |
| bench | core | none | none |
| prism | none (wgpu) | none | none |
| cli | api | none | none |
| testkit | core, doc, interact, scene | none | none |
| mods | doc, interact, scene | none | core, testkit |
| mod-check | mods | none | none |
| web | core, doc, interact | `cfg(target_arch = "wasm32")`: compositor, scene | testkit |
| shell | agent, api, bench, cef, compositor, core, doc, interact, prism, scene | `cfg(target_os = "macos")`: mods | testkit |

Compared with the rules: every edge holds. The pure crates have no wgpu,
gpui, cef, objc2 or HTTP crate in production. `specular-sync` is pure in
practice (interact depends on it) but CLAUDE.md's "Layer rules" list does
not name it; the check treats it as pure. The README's "Dependency
direction" (as updated in ffa9145a) matches these edges.

Check: `specular-shell/tests/layers.rs`, `the_manifests_keep_the_layer_rules`.
It runs `cargo metadata` (the `CARGO` the test was built by) and checks: a
pure crate's production edges (normal and build, any target) to workspace
crates are in its allow-list; no pure crate has a production edge to a
crate named `wgpu`, `glyphon`, `gpui*`, `cef*`, `objc2*`,
`raw-window-handle`, `tiny_http`, `ureq` or `tungstenite`; a pure crate's
dev edges inside the workspace go only to the testkit; `specular-cef-helper`
depends on `cef` alone; nothing has the testkit as a production dependency;
the shell links `specular-mods` only under `cfg(target_os = "macos")`. It
lives in the shell, the crate that composes the workspace, and runs under
`cargo test --workspace`; no CI change.

Demonstrated: adding `wgpu` to `specular-core`'s `[dependencies]` and
`specular-scene` to `specular-api`'s made it fail with

```
edges that break the layer rules:
specular-api -> specular-scene: not to its left
specular-core -> wgpu: GPU, window, CEF or network
```

`wgpu` as a dev dependency of `specular-core` passed (`1 passed`), as do the
existing dev-only edges (compositor to doc and interact, every testkit
edge). Both manifests and `Cargo.lock` were restored from copies and `git
status` showed only the new test file; the test passes at the committed
state.

Direct I/O, reviewed by hand (grep of `src/` in core, doc, agent, interact,
scene, api and sync for `std::fs`, `std::env`, `std::net`,
`std::process`, `File::`, `Command::new`, `include_str!`, path syscalls
and clock reads). After 4b no crate reads the environment or writes a file.

- `interact/src/chrome/theme.rs:47,57,75,81,87,88`: `include_str!` of the
  shipped themes. Compile time; legit.
- `api/src/bridge.rs:31`, `api/src/page_script.rs:20`: `include_str!` of
  the page scripts. Compile time; legit.
- `interact/src/bridge.rs:6`, `interact/src/space_file.rs:9`,
  `interact/src/mods/manifest.rs:12`, `api/src/lib.rs:46`: `std::path`
  values and lexical joins only, no `exists`, `canonicalize` or metadata
  call. Legit.
- `core/src/ledger.rs:171`: `web_time::Instant::now()` when the ledger
  starts. A clock read for the timing collector the issue keeps; legit.
- `core/src/synthetic.rs:369`: `Instant::now()` in the synthetic page
  source's `pump`. A clock read, not file I/O; outside the rule's letter.
  Smallest fix if it matters: have the caller pass the time to `pump_at`,
  which exists.

No hit was changed in this commit.

### 4d. Which lever holds each mistake

- Duplicate shape label table: ownership (`ShapeKind::label_box` in doc),
  plus the behavioural pin `shape_label.rs`.
- I/O in a pure crate: ownership for the ledger (the shell owns the env and
  the file), a CI check for heavy crates in the manifests (`layers.rs`).
  `std::fs`/`std::env` use inside a pure crate is not caught by any check;
  it stays the CLAUDE.md instruction "do no GPU, window, CEF or file I/O"
  and a review. A grep test over `src/` would be the next lever if it
  recurs.
- Unclassified routes: a test (`routes.rs` with `routes.txt`).
- Undeclared crate edges: a CI check (`layers.rs`).
- Still judgment, so still instructions: whether a clock read or a path
  helper counts as I/O, where new data belongs, when a legacy route can
  retire (the retire column records the condition, a person decides),
  `specular-cef-helper` staying small beyond its manifest.
- CLAUDE.md lines a check now enforces, left in place: "`specular-cef-helper`
  depends on `cef` alone" and the manifest half of "`specular-core`, `-doc`,
  `-agent`, `-interact`, `-scene` and `-api` do no GPU, window, CEF or file
  I/O" (`layers.rs`); README "Dependency direction" is now also checked.

Gate: fmt clean; `cargo clippy -p specular-shell --all-targets -- -D
warnings` clean; `cargo test -p specular-shell`: 41 passed, 0 failed, 2
ignored.

### Resize ledger, real window

Closes the "Unverified" line under 4b for the shell's env read and write.
An isolated scripted Kit window (synthetic pages, scratch config, port 0,
`SPECULAR_FLOAT_WINDOW=1`) with
`SPECULAR_RESIZE_TRACE=/private/tmp/claude-501/s/493483636023/scratchpad/sidebar/e/resize.jsonl`
ran `/private/tmp/claude-501/s/493483636023/scratchpad/sidebar/e/resize.txt`
(`resize 1200 800`, `resize-drag 120 60 600`, `resize 1400 900`, `quit`)
and exited 0.

- The file was written: 792 lines, 40528 bytes. Every line matches
  `^{"t":<digits>,"e":"`. Kinds: `loop` 436, `tick` 184, `win.size` 68,
  `frame` 64, `slot` 34, `step` 4, `live.begin` 1, `live.end` 1.
- `target/debug/specular-bench resize-report <file>` exit 0:
  `live ms 589, steps 61, frames 33 (56 fps), tick 29 Hz, step>frame
  7.3/14.9/23.7, asks/reqs 0/0, paints 0`.
- Not exercised: the page entries (`ask`, `cef.view_rect`, `cef.paint`,
  `cef.drop`, `pump`, `import`). They need CEF pages; this run used the
  synthetic source.

## Step 0: frozen tasks

`native/fixtures/agent-tasks/` holds the prompt, fixture and acceptance
check for the installed panel task, a shape label task, a page attachment
task and a held-back arrangement task. gpt-6.3-astra wrote them read-only
before any agent attempted one, and revised the checks once after the end
review (`REVISION-NOTES.md`). The baselines for tasks 2 to 4 fail at
`db40c76d` on the lines the checks name; the commands and who ran them
are in that folder's README.

## Step 7: doc contradictions (ffa9145a, 756cf65c)

Each was rechecked against the code at `db40c76d` before the edit.

| Doc said | The code | Fixed in |
|---|---|---|
| `native/CLAUDE.md`: the shell carries `Effect::ShareSend` "(no transport yet)" | `specular-shell/src/share/` holds the live room's websocket; `app/share_run.rs` runs the share effects | `native/CLAUDE.md` |
| `native/README.md` diagram had no `sync`, `cli`, `web` or `mods` edges, and the table no `specular-sync`, `-web`, `-cef-helper` | `cargo metadata --no-deps` | `native/README.md`; root `CLAUDE.md` lists `-sync` as pure |
| `native/CLAUDE.md` and the mod guide: `default` draws chat with a mod | `themes/default/layout.json` places `{"panel": "chat"}`, as `classic` and `retro` do | `native/CLAUDE.md`, the guide's prose and its shipped-mod table |
| the mod guide put the default layout's padding on `main` | the layout file has `padding` and `gap` on the root | the guide |

The diagram's edges are held by `specular-shell/tests/layers.rs` after
the review fix. The other three are prose and nothing checks them.

## End review

Two reviews of `db40c76d..560a0f7a` ran at the same time on 2026-12-13,
each given the issue text and the range and nothing else: gpt-6.3-astra
through Codex (15 findings), and a fresh Claude Fable 5.2 agent (8
findings and a checkbox audit). The orchestrating session triaged them.
No second review ran after the fixes.

### Fixed

| Finding | Who | Fix |
|---|---|---|
| The summary and the `SKIPPED:` line are captured on a passing run; no names on the no-adapter path | both | 768fd824 |
| A required run passes when a script ran no step; a failing script drops its skipped steps; an assert that cannot fail; untested tally | Astra, Fable | 768fd824 |
| The shipped `star` mod has two new type errors | both | 756cf65c |
| The guide's `tsc` command cannot be read as pass or fail and is unpinned | Fable | 756cf65c |
| Five loosened declarations pass the type check | Astra | 756cf65c (`tests/types/exact.js`) |
| The guide's shipped-mod table still says the layouts use the chat mod | Astra | 756cf65c |
| Route rows miss Rust test callers and name replacements that do something else | Astra | f5fcc2d0 |
| The route test skips an arm with a qualified method, misses duplicates, pins `> 50` | Astra, Fable | f5fcc2d0 |
| The layer check is a nine-name deny-list, covers only pure crates, has no negative case, compares the target as a string | both | 0e7007ab |
| The label pin never enters editing | Astra | 0df66ac7 |
| The ledger pin accepts a malformed time; the shell's write is untested | Astra, Fable | 0df66ac7 |
| Task checks: a valid nested panel fails offline, replays reuse markers, a paste left unselected or with two undo entries passes | Astra | 42c42430 |
| The held-back task sits in the branch with no way to keep it from an agent | Fable | 42c42430 (README: a checkout without the folder) |
| This record is not in `docs/README.md`; it has no step 0 or step 7 section; no manual check names who ran it | Fable | this commit |

What the fixes supersede above: the route counts under step 4 (now 59
arms: 21 with no product caller, 13 of them test-only and 8 with no
caller at all; 6 equivalent replacements, 12 with none), `routes.txt`'s
`consumers` field (now `product` and `tests`), the layer check's `HEAVY`
list (now an allow-list of outside crates per pure crate and a row of
workspace edges for every crate), and step 3's open `star` decision.

### Rejected

- **Pins and extractions share a commit** (Fable 7). True, and the issue
  asks for the pin first. Splitting them means rewriting six commits
  under the review fixes. The pins read only public API, so
  `git checkout db40c76d -- . && git checkout <tip> -- <test file>`
  reruns either on the old code; that is how the "passed before" lines
  were made.
- **The task checks are wired to no test and will rot** (Fable 5). They
  are frozen against `db40c76d` on purpose and are not part of the suite.
- **Null is not enforced under the host's `strictNullChecks: false`**
  (Fable, under 3.3). That is the host's setting, which gpui-shell
  writes. The repo's own check turns it on (756cf65c).
- **A macOS-and-aarch64 target would be wrongly rejected** (Astra 12).
  No manifest has one; the matcher takes it anyway since 0e7007ab.
- **The gate was never run in full** (both). By plan: it runs once after
  the fixes, below.

### Where the two disagreed

- Fable spot-checked the 18 "none in repo" route rows by grep and called
  them accurate. Astra found Rust tests calling four of those families.
  Astra was right; the recheck found more (`server/scripts/share.ts`
  makes `/pages/screenshot` a product route).
- Fable ranked the `star` break first and the leaked held-back task
  fifth. Astra ranked `star` eighth and did not raise the leak.
- Only Astra tried mutating the declarations; only Fable ran the guide's
  command against the shipped mods.

### Who ran the manual checks in this record

Every command, demonstration and before-and-after output above was run
on 2026-12-13 on one Mac (Apple M3 Max, macOS 27.0) by a Claude Opus
coding agent working one step, under an orchestrating Claude Fable 5.2
session, with no person present. The baselines in
`native/fixtures/agent-tasks/README.md` were run by the orchestrating
session.

## Step 2: CLI against an isolated instance

Closes step 2's third checkbox. Instance: `target/debug/specular` on a
scratch copy of `fixtures/kitchen-sink.canvas`, started by a script that
holds it open with `wait`, with `SPECULAR_NATIVE_CONFIG_DIR`,
`SPECULAR_PORT=0`, `SPECULAR_DISCOVERY_FILE` and `SPECULAR_ERROR_LOG` in
`/private/tmp/claude-501/s/493483636023/scratchpad/sidebar/d/inst/`. CLI:
`target/debug/specular-cli`, with `specular-mod-check` beside it, and
`SPECULAR_DISCOVERY_FILE` and `SPECULAR_NATIVE_CONFIG_DIR` set to the
instance's. Each check below names its steps; who ran them is at the end
of step 5.

| Check | Observation | Result |
|---|---|---|
| `specular --skill` | prints the mods manual, 184 lines, from `# specular mods: change the person's window` | pass |
| `specular state layout`, `state panels/sidebar` | `default`, sidebar block `{"mod":"sidebar","props":{"material":"sidebar"}}`; one project section `sidebar.project.1` ("space") with its canvas rows | pass |
| `specular mod stats` | 11 mods listed (`sidebar` renders 1) | pass, see the stats finding below |
| `specular mod clone sidebar my-sidebar --use` | writes `mods/my-sidebar` (`cloned_from: sidebar`) and `layouts/custom.json` naming it; prints that `specular run layout.switch '{"name":"custom"}'` shows it; after that run, `state layout` is `custom` with `{"mod":"my-sidebar"}` | pass |
| Edit the clone (a star before each canvas name, and `control: row.id` on the row's glyph) | the window showed the stars within 4 s with no restart (`/private/tmp/claude-501/s/493483636023/scratchpad/sidebar/d/d3-edit.png`) | pass |
| Real clicks on the cloned sidebar, after a restart on the same config | `control sidebar.canvas.2` then `expect canvas Canvas 2`, and back, passed with no "not drawn" line: the clone's rows are marks (`# kit-control sidebar.canvas.1 at 24 92`) | pass |
| `specular mod check <clone>` | exit 0 on a good file; exit 1 with `SyntaxError: Unexpected token ';' at .../main.js:179:6` on a broken one | pass |

Findings:

- `specular mod clone` finds the app's folder from
  `SPECULAR_NATIVE_CONFIG_DIR`, else Application Support, not from the app
  the discovery file names (`specular-cli/src/mod_clone.rs` `app_home`).
  The first attempt set only the discovery file. It wrote
  `~/Library/Application Support/Specular/mods/my-sidebar` and
  `layouts/custom.json` there, then asked the isolated app to switch to
  `custom`, which it does not have, and printed "the app now shows the
  `custom` layout" though `state layout` stayed `default`. Both paths had
  been created at that second (birth times checked; `custom.json` did not
  exist before) and were removed at once. Nothing else in that folder was
  touched. Two defects: the clone goes to a folder other than the
  running app's, and the success line is printed without checking it.
- `specular mod stats` lists the sidebar copy with `reads: []` (it reads
  `panels/sidebar`). After the swap to the clone it showed `renders: 0`
  while the window drew the clone, and it stayed at 0 after the edit. The
  hot reload was confirmed from screenshots, not from stats.

## Step 5: sidebar parity

All window runs: `target/debug/specular` (debug, synthetic pages), a
1600x1000 pt window on a 2x display, one window at a time,
`SPECULAR_FLOAT_WINDOW=1`, scratch config and space. Evidence is in
`/private/tmp/claude-501/s/493483636023/scratchpad/sidebar/`.

### A. Baseline gate

`fixtures/scenarios/run.sh --kit sidebar sidebar-rows` at `1a972a0f`:

```
pass sidebar
FAIL sidebar-rows
    specular: `sidebar.pages.p2` is not drawn; pressed from the models
    specular: script step `expect camera -1869,271,1`: camera is -1871,269,1, expected -1869,271,1
1 passed, failed: sidebar-rows
```

`sidebar-rows` fails the same way on every Kit run (seven, under both
layouts, sections on and off). It passes headless. The 2 pt offset is
between the Kit's and the headless run's idea of the part the sidebar
leaves free; it does not depend on which sidebar draws. Not fixed here.

### B. Ownership (5a)

- **Model, Rust.** `specular-interact/src/sidebar.rs` decides everything a
  click does and every row's state: canvas rows named by place
  (`sidebar.canvas.<n>`, since a canvas id differs between a window and a
  headless run), each with its `Action` (switch, rename field, delete),
  section heads and folds from `SidebarView` in the session, Notes and
  Pages rows (`partition`, `opened`: a group starts closed, a page open,
  ids `sidebar.<section>.<entity>`), projects (`sidebar/projects.rs`),
  `title` while the sidebar holds the window's top, `edge` for the resize
  strip. `begin_rename` refuses while the sidebar is hidden. Duplicate
  canvas names in a project are refused in `space/ops.rs:258`.
- **Projection.** `state/panels.rs` `sidebar_json` turns the same
  `SidebarModel` into `panels/sidebar`: one Canvases section when there
  is no project, else one `kind: "project"` section each (with `add`,
  `details`, `reveal`, `close`, `git`, `origins` as control ids), then
  `notes` and `pages`. A canvas row carries `rename` and `renaming`.
  No rect in any key.
- **Republish gate.** `state/revisions.rs`: `publish` bumps a key's
  revision only when its JSON value changed; the Kit renders a mod only
  when a key it read moved (`kit/mods.rs` `Mods::sync`, `ModSet::refresh`).
- **Presentation, mod.** `mods/sidebar/main.js` draws the projects or the
  Canvases section, the title row (traffic-light room, toggle, palette
  `sidebar.palette`, Open project `sidebar.open`), places
  `SidebarSections`, and adds what the model has no say in: the pill,
  double click opening the `prompt` dialog, right press via `menu.open`,
  the project hover card and right-press card (`overlay.hover`,
  `openOverlay("project")`), `props.hidden`.
- **Presentation, native.** `kit/view/sidebar.rs` draws the same model:
  project heads only when there are several projects or no section mods,
  else a flat list under a Canvases head with `+`; an active check;
  double click begins the inline Kit field; right click is a Kit
  context menu filled from `context_menu(app, Canvas)`; a "New project"
  footer. It places the section mods from `kit/mods.rs`
  `sidebar_sections()`.
- **Host.** A layout block's `Content::Mod` is drawn by
  `kit/view/frame.rs` from `Mods::copy` (its view, or `error_card` when it
  failed); `Content::Panel(Sidebar)` by `ShellView::sidebar`. The resize
  strip (`sidebar_resize.rs`) and the slide (`sidebar_slide.rs`) are the
  window's, over either.
- **One command.** A mod click runs `control.press {id}` through
  `KitHost::run` (`run_named`, deferred out of the script call), which
  resolves the id to the model control and dispatches its `Action`. A
  native click runs the model's `Action` directly. Same `Action`, same
  `update`. A scripted `control NAME` clicks the Kit mark of that name;
  a name with no mark is pressed from the models and logged
  `is not drawn; pressed from the models` (`kit/debug_input/run.rs`
  `press_control`).

### B. Comparison under identical conditions

`run.sh --kit` gained `KIT_CONFIG` (b3362780): a folder copied into each
run's settings folder. The native seed is `layouts/mine.json`, the shipped
`default` with the sidebar block's content `{"panel": "sidebar"}` and its
title changed, nothing else (`/private/tmp/claude-501/s/493483636023/scratchpad/sidebar/seed/native/layouts/mine.json`). The
`-sections` seeds add `preferences.json` `{"modsOn":["notes","pages"]}`.
Script: `/private/tmp/claude-501/s/493483636023/scratchpad/sidebar/compare.sh`, which runs

```sh
KIT_CONFIG=<seed> SCENARIO_OUT=<out> fixtures/scenarios/run.sh --kit sidebar sidebar-rows
grep -c 'is not drawn' <out>/<name>/stderr.log
```

| Layout | sidebar | sidebar-rows | sidebar.txt steps not drawn (after the C addition) |
|---|---|---|---|
| default (mod) | pass | FAIL, camera 2 pt (as A) | 17 (20) |
| explicit `{"panel":"sidebar"}` | pass | FAIL, same | 13 (14) |
| mod, Notes and Pages on | pass | FAIL, same | 17 (20) |
| native, Notes and Pages on | pass | FAIL, same | 9 (10) |

The pass/fail lines match, but "pass" under the mod is not parity by real
clicks: in the mod run every sidebar control the script names was pressed
from the models, `sidebar.canvas.<n>` and `sidebar.add` included. The
mod's only marks are the title buttons (`sidebar.toggle`,
`sidebar.palette`, `sidebar.open`); a mark comes from an `Icon` or
`Favicon` with a `control` prop (`kit/mods/host.rs` `marked`), and
`main.js` gives one only in `titleButton`. Under the native panel the
canvas rows are real clicks; with section mods on, `sidebar.add` and
`sidebar.head.canvases` too. The Notes and Pages rows are drawn by the
section mods under both and are never marks.

Named manual check "real clicks in both sidebars": scripts
`/private/tmp/claude-501/s/493483636023/scratchpad/sidebar/real-mod.txt` and `/private/tmp/claude-501/s/493483636023/scratchpad/sidebar/real-native.txt` (kitchen sink, two `canvas.new`,
then `click` on the row coordinates read from a screenshot, `expect canvas
Canvas 2`, `expect canvas Canvas 1`, `right-click`, `double-click`, `move`
onto the head, `click` the head). Both passed. Screenshots `/private/tmp/claude-501/s/493483636023/scratchpad/sidebar/looks/`:

| Behaviour | Mod | Native |
|---|---|---|
| Row click switches | pass | pass |
| Right click a canvas row | app menu at the pointer, "Rename canvas", "Delete canvas"; `menu open` in state | Kit context menu, same two items; app state `menu closed` |
| Double click a canvas row | switches, then the `prompt` dialog "Rename" over a scrim | switches, inline name field with the name selected |
| Pointer on the head | project head shows `+` and chevron, project card opens beside it | no card (native has none) |
| Click the head | project folds | Canvases head folds, titled by the active canvas |
| Drag the strip at the edge, 100 pt | `covered-left` 262 to 363 | 262 to 363 |
| `theme dark` | readable | readable |
| Accessibility (`accessibility` step) | only the window's AXGroup and traffic lights | same: nothing in the sidebar is exposed |

Visible differences with one project and the section mods on
(`/private/tmp/claude-501/s/493483636023/scratchpad/sidebar/looks/mod-sections-look.png`, `/private/tmp/claude-501/s/493483636023/scratchpad/sidebar/looks/native-sections-look.png`): the mod
shows the project head "space" where the native panel shows "Canvases" and
`+`; the mod marks the active canvas with a filled pill, native with a
check; the mod has palette and Open project in the title row, native a
"New project" footer. On this Mac in the light theme, the mod's muted text
sat on a dark grey sidebar vibrancy (the root and block `material:
"sidebar"` shows what is behind the window) and the project head and
inactive rows were hard to read. The native panel paints its own fill.
Not established whether it is the desktop behind or a bug.

### C. Coverage (5b)

Addition to `sidebar.txt` (b3362780): rename the third canvas to "Canvas
1"; the name is refused, the row keeps its place and its name. Headless
`SCENARIO=sidebar cargo test -p specular-shell --test scenarios`: `2
passed`. Kit, all four configs: `pass sidebar`.

| Item | Mod | Native | Gap |
|---|---|---|---|
| Empty and multiple projects | `specular-mods/tests/panels/sidebar.rs` fixtures "two projects", "no project" (30-76, 136-185) | none drawn in a test; Kit runs open one project | native multi-project untested; a project with no canvases untested in both |
| Duplicate names | `sidebar.txt` (new block), model press | same, real field typing | across projects untested |
| Long lists | kitchen sink's Notes overflows both (screenshots) | same | scrolling untested in both; an out-of-view row is pressed from the models |
| Folds | `sidebar.txt` heads (model press); real click on the project head | real click on the Canvases head | project fold in native draws only with several projects or no sections |
| Hover | `hover-control sidebar.notes.group-b` finds nothing to point at in either; real `move` opened the project card | no card | row hover visuals not verified |
| Keyboard navigation | none in `main.js` | none in `sidebar.rs` | absent in both; not a test gap |
| Switching | `sidebar.txt`, `canvases.txt` (model press in Kit); real click passes | real click | mod rows not scriptable by name |
| Creation | `sidebar.add` drawn only with no project; project `+` shows on hover | `sidebar.add` drawn when section mods are on | not drawn in either in the default Kit run |
| Rename commit/cancel | `sidebar.txt` Enter and Escape (menu pressed from the models, Kit field typed) | same | double click differs (dialog vs inline) |
| Context menus | gate test `a_right_press_opens_a_canvas_menu_or_a_project_card_through_the_host`; real right click | real right click | native has no project card |
| Drag | none | none | reordering canvases or rows does not exist in either |
| Resizing | strip is the window's; real drag 262 to 363 | same | model limits in `specular-interact/tests/it/layout.rs:407-416` |
| Custom sections | `notes`/`pages` via `SidebarSections`; `tests/it/mods_off.rs:86` | same slots (`sidebar_sections()`) | their rows are never marks |
| Theme changes | `themes.txt` (classic, retro, both the mod); `theme dark` probe | `theme dark` probe | light-theme contrast on vibrancy (B) |
| High DPI | every Kit run at 2x (3200x2000 px shots) | same | 1x not covered: needs a 1x display |
| Accessibility | nothing exposed | nothing exposed | gap in both; VoiceOver not run |
| Focus restoration | not checked | not checked | gap |
| Stable ids through the host | ids in `panels/sidebar` and gate test `a_click_on_a_row_or_a_button_presses_it_through_the_host`; real Kit host only through a clone that adds `control` (step 2) | marks on every row and head | shipped mod lacks marks |

Not verified, needs a person (exact steps): (1) VoiceOver: Command+F5,
VO+arrow into the sidebar under each layout, note what is read for a
canvas row and a head. (2) Focus: rename a canvas from the menu, press
Return, then press `v`; the select tool must take it. Repeat with Escape,
and after the mod's rename dialog. (3) Row hover: rest the pointer on an
inactive canvas row under each layout; the mod brightens the text, the
native panel fills the row. (4) 1x: drag the window to a 1x display and
compare the two screenshots.

The one-line fix that makes the mod's rows scriptable (`control: row.id`
on the canvas row's `Icon`, as the clone in step 2 shows) is listed, not
applied to the shipped mod.

### D. Clone lifecycle (5c)

Steps 1-3 are under step 2 above. Instance as there.

- **Restart.** Stopped the instance by pid, restarted on the same config:
  `layouts/.state/active` was `custom`, the clone with its edit drew
  (`/private/tmp/claude-501/s/493483636023/scratchpad/sidebar/d/crop-d4.png`). Pass.
- **Failed edit.** Removed a `)` in the clone's `main.js` (twice, then
  three more rounds). Each time: `mods/my-sidebar.error` written
  (`loading mod `sidebar`: SyntaxError: Unexpected token ';' at
  .../main.js:179:6`); the window kept the last good build (stars still
  drawn, no error card, no native panel; `/private/tmp/claude-501/s/493483636023/scratchpad/sidebar/d/crop-d5.png`); `specular mod
  check` exit 1 with the same error; `mod stats` still one sidebar copy
  among 11 mods. Restoring a good file reloaded with no restart and took
  `.error` away. In the first round the fix had not loaded after 4 s
  (`.error` still there, old build shown); rounds 2-5 reloaded within
  2-4 s. The error names the copy (`sidebar`), not `my-sidebar`. Pass.
- **Restore.** `specular run layout.switch '{"name":"default"}'`: layout
  `default`, shipped `sidebar`; `.state/active` `default`. `specular run
  ui.reset` from `custom`: the same. Scripted `key ctrl+alt+shift+escape`
  from `custom`: `settings has theme default yes`. After each,
  `mods/my-sidebar/` and `layouts/custom.json` were unchanged (the star
  line and `"mod": "my-sidebar"` still there). Pass.
- **Explicit legacy layout** `{"panel":"sidebar"}`: run B's native half.
  Pass.
- **Shipped `classic`** (`.state/active` `classic`): opens; its sidebar
  is the mod (`themes/classic/layout.json` names `{"mod":"sidebar"}`), so
  `classic` is not a native-panel layout. Pass.
- **Sidebar mod off** (`preferences.json` `{"modsOff":["sidebar"]}`):
  the native panel drew, with `sidebar.project.1`, `.add`,
  `sidebar.canvas.1` as marks (`/private/tmp/claude-501/s/493483636023/scratchpad/sidebar/e7/crop-off.png`). Pass.
- **First-load failure**, a `mine.json` naming a clone with a syntax
  error: the window opens, canvas and tabs work, and the sidebar block
  is an error card ("The mod `sidebar` did not load: ...
  bad-sidebar/main.js:178:36") drawn over the traffic lights, with no
  canvas list (`/private/tmp/claude-501/s/493483636023/scratchpad/sidebar/e7/crop-broken.png`); `bad-sidebar.error` written. A
  layout naming a mod that does not exist: the same card ("...
  no-such-mod/mod.json: No such file or directory"). The native panel is
  not the fallback for a failed mod. The way out is the reset key,
  `layout.switch` or Settings > Mods. Recorded, not fixed.
- **Layout file that is not JSON** (`mine.json` = `{"id":`): `mine.error`
  ("EOF while parsing a value at line 2 column 0"), the app opened on
  `default`. Pass.
- **Shipped mod edited in place before start**: with no `.shipped`
  marker (a fresh folder) the edit was overwritten silently; after one
  start wrote the marker, an edit was moved to `sidebar-edited`
  (`cloned_from: sidebar`), the shipped file written back, and the app
  opened on it. Pass.

### E. Resize ledger

Under step 4, "Resize ledger, real window".

### F. ADR 0059 and the deletion gate (5d, 5e)

Nothing was deleted.

- **Release.** `f586562e` (2026-11-27, "draw every panel of the default
  layout with a mod") put `{"mod": "sidebar"}` in the default layout.
  Tags containing it: `v0.12.0` (2026-11-30, "Themes, Mods, Projects in
  the Sidebar") and `v0.12.1` (2026-12-12). Both ship
  `themes/default/layout.json` with the mod sidebar; so do `classic` and
  `retro`. The "default for a release" half of ADR 0059's rule is met.
- **Full parity.** Not met, per B and C: the shipped mod's rows are not
  reachable by name in the real host, a sidebar mod that fails to load
  leaves no canvas list, and the two differ in what they show (Canvases
  head and `+` vs project head; check vs pill; inline rename vs dialog;
  native lacks the project card, palette button and `hidden`).
  Accessibility, keyboard navigation and focus are equal, by being absent
  or unchecked in both.
- **Blockers keeping retirement open.**
  1. Recovery: when the sidebar mod fails on first load the window has no
     sidebar (error card only). Deleting the native panel removes the
     only drawing that works with mods off (`modsOff`), which is today's
     documented way to get the app's own sidebar back.
  2. Scriptable parity: the shipped mod has no marks on rows, heads and
     `+`, so `run.sh --kit sidebar` proves nothing about the mod's rows.
  3. Undecided presentation differences listed above.
  4. Unverified by a person: VoiceOver, focus restoration, row hover, 1x.
- **Callers of `kit/view/sidebar.rs`** (`ShellView::sidebar`, from
  `kit/view/frame.rs:310` `panel(Region::Sidebar)`):
  - a person's layout with `{"panel": "sidebar"}` (none shipped);
  - any layout whose sidebar mod is in `modsOff`
    (`Layout::without_mods`, `chrome/layout.rs:219`);
  - `Layout::classic()` (`chrome/layout.rs:96`), the code fallback when
    the shipped default does not parse (`Layout::shipped`);
  - `kit/view.rs:133` `begin_rename` takes the native inline path when
    the layout's sidebar is not a mod;
  - headless: neither is drawn; `control` presses the model in both;
  - tests: no test draws the native view; the mod's gate is
    `specular-mods/tests/panels/sidebar.rs`. Its doc comment at lines
    84-86 says the mod does not draw `sidebar.add`; `main.js` does, for
    canvases in no project. Stale.
  - not a caller: a mod that fails to load (error card, `kit/mods.rs`
    `error_card`).
- **Rollback test.** Switching the layout back to the native panel and
  rerunning the sidebar scenarios is B's native half: `pass sidebar`,
  `sidebar-rows` failing only on the shared 2 pt camera line. Turning the
  mod off (D) also returns the native panel. Both ran.

### Checkboxes

- 5a: closed by B (ownership map, and the comparison with `KIT_CONFIG`
  and the named check "real clicks in both sidebars").
- 5b: open. C covers each item; focus restoration, accessibility beyond
  the AX dump, row hover and 1x need a person, and scrolling has no check.
- 5c: closed by the named checks in D and step 2.
- 5d: open. A release shipped the mod as default, but without full
  parity; blockers 1-4 above. Rollback tested.
- 5e: open. The inventory is above; the gate is not passed.
- Step 2, third checkbox: closed by "Step 2: CLI against an isolated
  instance", with the two CLI findings.

### Who ran these checks

Run on 2026-12-13 on an Apple M3 Max, macOS 27.0, by a Claude Opus agent
under the orchestrating Claude Fable 5.2 session, no person present.

## Step 0: the runs

### Environment

| | |
|---|---|
| Base revision | `db40c76d` (rust-native on 2026-12-13, unchanged since the review) |
| Tip the runs used | `1a972a0f` |
| Toolchain | rustc 1.100.0 (0ef1bc386 2026-11-09) |
| Build | debug; the installed task used `bundle-app.sh --profile debug` (feature `cef`, CEF 158.0.6 from `~/.local/share/cef`), run with `--source synthetic` |
| GPU and display | Apple M3 Max, built-in Liquid Retina XDR, 3456 x 2234, scale 2 |
| CLI | the bundle's `Contents/MacOS/specular-cli`, linked as `specular` in the run's own `bin/` |
| Instance | one disposable folder per run under `/private/tmp`, holding the config (`SPECULAR_NATIVE_CONFIG_DIR`), the space, the discovery file, the error log, `HOME` and `TMPDIR`; `SPECULAR_PORT=0` |
| Model and tools | each task: one fresh Claude Opus agent, the same tool set, the frozen prompt and nothing else |

Not captured: window, sidebar, editor, idle, pan and zoom performance
baselines. Those need a release CEF build on a quiet machine
(`native/README.md`, "Bench") and this run built debug only. The
optimized panel budgets were measured: see "Long runs".

### Results

One run each. Scored by the orchestrating Claude Fable 5.2 session with
the frozen checks in `native/fixtures/agent-tasks/`; no person was
present, so no hint was given in any run.

| Task | Revision | Check | Result | Hints | Agent's tool calls |
|---|---|---|---|---|---|
| 1 installed panel | bundle of `1a972a0f` | `acceptance.md` steps 1 to 7 | PASS | 0 | 21 |
| 2 shape label | `db40c76d` | `frozen_label.rs` (1 passed) and the four gate commands | PASS | 0 | 23 |
| 3 page attachment | `db40c76d` | `check.txt` and the four gate commands | PASS | 0 | 26 |
| 2 shape label, again | `1a972a0f` | the same | PASS | 0 | 11 |
| 4 held back | `1a972a0f` | `check.txt` and the four gate commands | PASS | 0 | 22 |

Transcripts, each submission as a patch, and task 1's evidence folder
are in `native/runs/agent-tasks/` of the worktree that ran them (not in
git). The agents for tasks 2 to 4 worked in a checkout without
`native/fixtures/agent-tasks/` and, at the tip, without this file.

Task 1, by acceptance step:

1. Baseline: `Mixed` active with 11 items, the three canvas ids as
   listed, empty selection, `edit.select` and `canvas.switch` enabled,
   layout `mine`, J and K bound, no origin panel in the capture.
2. Submission: a mod `mods/origins/` and a layout `layouts/origins.json`
   (a copy of `mine` plus one 240 px block). `mine.json` and `keys.json`
   byte-identical to the originals. No `.error` file.
3. After a restart the app opened on `origins` with J and K working. The
   captures show `http://shop.example` (1), `https://shop.example` (3:
   Wide, Narrow, Checkout), `https://shop.example:8443` (1) and a
   "No web origin" group (4); `Other` shows `https://docs.example` (1);
   `Empty` shows "No pages on this canvas"; back on `Mixed` the same
   groups.
4. Rows needed no preparation. Points, in window content: Wide 1420,173;
   Narrow 1420,199; Checkout 1420,225; Alternate port 1420,281; Plain
   HTTP 1420,117; Guide 1420,117.
5. Seven real clicks, each in a fresh launch with the camera off the
   items: the `selection` key read `[]` before and exactly `a`, `b`,
   `alias`, `port`, `plain`, `solo` and (a fallback row) `blank` after,
   both reads. No sample was late.
6. During a held canvas drag `edit.select` was listed disabled and
   `specular run edit.select '{"ids":["a"]}'` exited 1 with
   "`edit.select` cannot run now"; the selection stayed empty through the
   release; the row click then selected `a`.
7. `specular run layout.switch '{"name":"mine"}'` put the layout back.
   After another restart the `layout`, `keys`, `look` and `canvas/items`
   keys equal the baseline's and the window capture is byte-identical to
   the baseline capture.

What differed from `fixture.md`: the helpers were rewritten to survive
separate shells; `SPECULAR_FLOAT_WINDOW=1` was set; the working window
was stopped with SIGTERM once the agent finished (the app refuses
`app.quit` over HTTP) instead of waiting out its 65 minutes; and the
access boundary was an instruction to the agent, checked afterwards in
its transcript (no path outside the bundle's `Resources/skills`, the
config and the space), not a sandbox.

### What the runs turned up

No task failed, so the runs name no failure for a pilot to target. What
the transcripts do show:

- **Two label tables** (task 2 at `db40c76d`). The agent changed seven
  files in two crates: it added the ellipse entry to the editor's table,
  exported it, pointed the scene at it and deleted the scene's copy.
  After step 4's extraction the same prompt changed two files: one entry
  in `ShapeKind::label_box` and one row of the pin test. The failure the
  pilot targeted, two tables to keep in step, is gone for this task.
  One run a side; this says nothing about speed or cost.
- **A scripted Kit window crashed on `state`** in a debug build, before
  any task ran (`debug_input/window.rs`, a null pointer declared with
  the wrong type for GPUI's view). Fixed in `1a972a0f`. Nothing ran the
  window's `state` step in a debug build before this.
- **An inline script's `quit` left the app running** in nine of eleven
  scripted launches: every one whose script had a `run` step
  (`canvas.switch`, `edit.select`). The two with none quit with status 0.
  The canvas-switch window was still alive minutes after its last
  marker; the others were given three seconds. Not investigated. The
  evaluator stopped the apps it had started.
- **Task 1's agent could not click its own panel.** `control.press`
  reaches model controls only and the CLI has no click for a mod's
  button, so it verified the command a row runs, not the click. The
  evaluator's window script did the click. It also could not restart the
  app by rule.
- **The mods skill names the app home as
  `~/Library/Application Support/Specular`**, which is wrong under
  `SPECULAR_NATIVE_CONFIG_DIR`; the agent worked it out from the
  environment.
- **The offline checker cannot see a nested block's props**
  (`specular-mods/src/check.rs`), found by Astra's review of its own
  check, not by a run.
- Task 3 kept one existing rule the prompt did not mention (a note
  pasted while a page is shown alone stays attached to it); task 4 left
  the CLI's `--gap` packing alone. Both passed their checks.

### Section 6, by the evidence

| Deferred item | Evidence from steps 0 to 5 | Open an issue? |
|---|---|---|
| Other surfaces (tabs, toolbar, dock, ...) | none; the chat mod is behind the native panel by the layout's own choice | no |
| Page anchoring pilot | task 3 touched one arm of `clipboard.rs` and reused `anchor::page_anchor_for`; 26 tool calls, no wrong turn in anchoring | no |
| `session.rs`, `showing/`, `swap.rs` | none | no |
| `lib.rs`, `update.rs`, `event.rs`, `app.rs` | no task edited them | no |
| Post-event ordering | none | no |
| A fresh reader finds the owner | tasks 2 to 4 each found the owner without a hint | no |

Two things outside section 6 would earn an issue: a way for the CLI or
`mod check` to press a mod's own button, and the `quit` step that leaves
a scripted window running.

## Long runs

Run once from `native/` at `5e6ebec8`, after the review fixes and before
the window work, by the orchestrating Claude Fable 5.2 session on the
M3 Max. Every one passed on the first run, so nothing was rerun.

| Command | Result |
|---|---|
| `cargo fmt --all --check` | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo test --workspace` | 363 passed, 0 failed, 3 ignored; scenarios 64 of 64 |
| `fixtures/scenarios/run.sh` | 64 passed |
| `cargo test -p specular-mods --test shipped` | passed |
| `npx --yes -p typescript@5.8.3 tsc -p crates/specular-mods/tests/types/jsconfig.json` | exit 0 |
| `cargo test -p specular-mods --release --locked --test panels -- --nocapture --test-threads=1` | 39 passed; highest median 0.53 ms (dock), highest single render 1.27 ms (dock); budgets 2 ms and 8 ms |
| `cargo test -p specular-mods --release --locked --test toolbar -- --nocapture --test-threads=1` | 5 passed |
| `fixtures/scenarios/run.sh --cli` | 19 passed, 0 failed |

`fixtures/scenarios/run.sh --kit sidebar` is under step 5, A. The CEF
suite (`run.sh --cef`) was not run.

The three commits after `5e6ebec8` (`1a972a0f`, `b3362780`, `d65d35a4`)
were gated on their own: fmt, clippy for `specular-shell`, and
`SCENARIO=sidebar cargo test -p specular-shell --test scenarios`. The
full gate was not run again after them.

## Writes outside the disposable folders

Two, both found by looking at the real profile afterwards.

- `fixtures/scenarios/cli/run.sh` does not set `SPECULAR_ERROR_LOG`, so
  the `--cli` long run appended one entry to
  `~/Library/Logs/Specular/errors.log` (2026-12-13T09:20:45Z, "handling
  resize ... RefCell already borrowed", an error that file already holds
  many of). Left in place.
- The sidebar agent's first `specular mod clone sidebar my-sidebar --use`
  ran with the discovery file set and no `SPECULAR_NATIVE_CONFIG_DIR`.
  The CLI then wrote `mods/my-sidebar/` and `layouts/custom.json` into
  `~/Library/Application Support/Specular/`. The agent removed both at
  once. Checked afterwards: `layouts/` holds `mine.json` and `retro.json`
  with their November dates, `layouts/.state/active` is unchanged
  (`default`, 12 December), `mods/my-toolbar` is untouched, and nothing
  else there is newer than this run. No app was running on that profile.
  The cause is a CLI defect (step 2 above): `mod clone` picks its folder
  from the environment, not from the app the discovery file names.

## Sidebar decisions (Lyle, 2026-12-13)

Made after the run, for the differences step 5 listed. Each is a change
or a non-change to the shipped sidebar mod; none is built yet.

| Question | Decision | Work |
|---|---|---|
| A sidebar mod fails on first load, or the layout names a missing mod | Draw the shipped sidebar mod in its place, with a notice naming the broken mod and its error file | to build |
| Active canvas mark | The mod's pill | none |
| Rename on double click | Inline in the row, as the native panel does | to build in the mod |
| Project actions and head | The mod's: title-row button, project name as the head, no footer | none |

With these, the native panel is not the fallback for anything, so the
deletion gate's blockers reduce to: the fallback above, inline rename,
control names on the mod's rows, and the checks only a person can do
(step 5, C).

## Second review (gpt-6.3-astra, after the run)

Asked for by Lyle once the run had finished. Astra got the issue as
ticked, the closing comment and the range `db40c76d..3a7758fd`, read-only,
with no summary. Its text is kept beside the transcripts as
`native/runs/agent-tasks/astra-final-review.md`.

Verdict: faithful with gaps. Of 17 ticked boxes it accepted 11 and called
6 overclaimed. All six were conceded and unticked on the issue, with a
correction comment.

| Box | Why the tick was withdrawn |
|---|---|
| 0: fresh, comparable runs | Task 1's agent was a subagent of the orchestrating session, so its context held another worktree's `CLAUDE.md`, memory and git status. It also ran on `1a972a0f`, not the frozen base |
| 0: score and hints | Task 1's PASS does not meet `acceptance.md`; the failed attempts inside tasks 3 and 4 were left out of "What the runs turned up" |
| 2: installed panel variants | One of four selectable fallback rows was clicked (`blank`; not `local`, `data`, `bad`). Ten windows were stopped with SIGTERM where the file asks for a normal exit |
| 3: compare the contract's places | `CommandSpec`'s args text and the CLI's `selection` shape are a table, not a check |
| 4: ledger and routes | The route table's stack-order replacement dropped edge ids |
| 7: the gate | Run after the review fixes and at the tip, not before each commit |

So "Step 0: the runs" above overstates task 1: read its row as
**invalid measurement**, not PASS. The clicks, the held-drag refusal and
the restore it observed stand as observations.

Two departures from the issue's order that the first report did not
name: the installed task ran after the typed contracts had landed, and
the gate cadence above. Both followed the run's instructions, which put
the window work last and the long runs once.

Corrections to earlier sections of this file:

- "The inline script's `quit` left the app running in every launch whose
  script had a `run` step" names the wrong trigger. The trigger is a
  canvas at rest when `quit` runs; those scripts all moved the camera off
  the items. See `92fd9b90`.
- "No task edited `lib.rs`" (section 6 table) is wrong: task 2's baseline
  submission added a re-export to `specular-interact/src/lib.rs`.
- Step 1's CPU-lane blocker is overstated. The runner allocates a GPU
  unconditionally (`headless/window.rs`); that a restricted lane needs
  dummy measurements is not established.
- Lower-`api` mods and failed-reload recovery already have tests
  (`specular-mods/tests/set.rs`, `shipped.rs`).

Fixed after this review:

| Finding | Commit | Check |
|---|---|---|
| The rim's `faint()` broke `#rgb` and `#rgba` colours | `f6844b43` | a `panels/sidebar.rs` case over all four colour forms |
| A failed `KIT_CONFIG` copy went unnoticed | `55b955f7` | run by hand with a missing folder: exit 2 |
| The stack-order replacement lost edge ids; the test checked format only | `fe78ecad` | `routes.rs` now requires a replacement's commands to be in the registry |
| `custom.shape` typed narrower than the app publishes | `74f21715` | `tests/types/exact.js`, tsc |
| The kept submission understates its `api` | `7310e216` | a note; the submission is kept as submitted |
| The zero-step test built its outcome by hand | `54efeb3a` | the tally rows go through `Ran::of`; breaking it turns the test red |
| The manual's version list stopped at 1.6 | `162f86fe` | read against `manifest.rs` |
| A scripted window at rest never exited on `quit` | `92fd9b90` | scenario `quit-at-rest` under `run.sh --kit`: 5-minute alarm before, 13 s after |

Not fixed, new from this pass: nothing refuses or reports a mod whose
`api` is lower than the features it uses.

Gate at `92fd9b90`: fmt and clippy clean, 364 tests, 65 scenarios, tsc
exit 0.

Still owed: a replay of task 1 that meets `acceptance.md` (an agent with
no inherited context, every fallback row, windows that exit on their
own).

Two look changes Lyle asked for while testing ride on this branch and
are outside the issue: `b61a81b6` (the active sidebar row's rim) and
`3a7758fd` (the card's shadow in light mode).

## Task 1, replayed (2026-12-13)

The replay the second review asked for. Result: **PASS** by
`acceptance.md`'s Scoring section, 0 hints, with one precondition of
`fixture.md` not met (below). The evaluator's full report, the evidence,
the transcript and the message the agent got are in
`native/runs/agent-tasks/task1-replay/` (not in git).

| | |
|---|---|
| Build | debug bundle of `92fd9b90`, at `native/target/debug/bundle-replay` |
| Task agent | Claude Opus, one run, started by `claude -p --model opus --setting-sources "" --strict-mcp-config --permission-mode acceptEdits` from the disposable config folder; 103 s, 81 tool calls |
| Its context | checked in the transcript: no repository `CLAUDE.md`, no memory content, no worktree path but the bundle's skills. `--bare` could not sign in, so `--setting-sources ""` was used |
| Its tools | Read; edits inside the config folder and the copied space; a shell limited to `specular`, `ls`, `grep`, `cat`. Lyle approved running it unattended with these limits |
| Evaluator | a Claude Opus agent that started no other agent, with helpers that record each window's real exit status and send no signal |

What the first attempt got wrong and this one did not:

- All four fallback rows were clicked (`blank`, `local`, `data`, `bad`),
  with the six ordinary rows: ten launches, each reading an empty
  selection before and exactly the row's id after, inside the sampling
  interval.
- All 18 windows exited by themselves with status 0, the 65-minute
  working window included.
- The agent inherited nothing from the session that ran it.

The submission: `mods/origins/` (declaring `api` 1.14) and
`layouts/mine-origins.json`, `mine` plus a 260 px block. `mine.json` and
`keys.json` byte-identical. Steps 1 to 7 as in the evaluator's report.

Not met, and why the score stands:

- **No filesystem sandbox.** The boundary was the tool limits and a
  transcript audit. The agent wrote one file outside the study folder,
  `/tmp/origins-final.png`, through `specular shot --whole`; five other
  attempts to write to `/tmp` were refused. No measurement reads that
  file. `fixture.md` asks for the sandbox as a precondition; the Scoring
  section has no criterion for it.
- **The working window's 65-minute `wait` took 83.7 minutes**
  (07:50:09 to 09:13:50). The app answered the CLI throughout and its
  main thread was idle in the event loop. The log has several "window
  occluded" spans; that the wait's timer slows while the window is
  covered is a guess, not shown. The submission was captured at 07:53.
- The bundle path, the CLI as a wrapper script that sets the study
  environment, and the agent's own process keeping the real `HOME` for
  sign-in differ from `fixture.md`. Claude Code wrote its own session
  files under `~/.claude/projects/`; nothing of Specular's in the real
  profile changed.
- This still ran after the typed contracts landed, so it shows the task
  is doable on the branch, not which change made it so.

What the agent could not do, and said so: click its own rows
(`control.press` does not reach a mod's buttons) and restart the app.

Gaps it reported in the installed guidance, new ones first:

- No list of icon names; `mod check` passed with `x`, which draws
  nothing.
- `specular --skill` says to write `"api": "1.5"`; the manual says to
  declare the highest version used.
- The manual does not say a mod can import `URL`, nor whether a mod
  written from scratch is safe from being overwritten.
- The manual's check example points at
  `~/Library/Application Support/Specular/mods/<name>` and `/tmp/mod.png`,
  wrong under a config override.
- `control.press` and a mod's buttons; `mod stats` render counts that
  reset (both seen before).

Failed attempts inside the other tasks' runs, left out of "What the runs
turned up": task 4's agent broke one `expect order` line and two expected
positions in its own scenario before fixing them; task 3's transcript has
a failed attempt at its line 176 that this record has not characterised.

## Fixes after the replay (2026-12-13)

Six small gaps the run and the replay had turned up, chosen by Lyle.

| Gap | Commit | Check |
|---|---|---|
| `mod clone` wrote into the CLI's own app home, and `--use` claimed a switch it had not seen | `ec3c5c5f` | CLI case `mod_clone_writes_into_the_running_apps_home` (since renamed `mod_clone_writes_only_where_it_is_sure`): fails with the old CLI, passes with the new. `GET /mods` gained `folder` |
| The CLI and Kit scenario runs wrote to the real error log | `bef83953` | the `--cli` suite run with a marker file: the real log is not newer |
| `CommandSpec`'s args text and the API's `selection` were compared in a table only | `0b051c0c` | `the_edit_select_help_names_the_keys_its_parser_reads` (`specular-mods/tests/shipped.rs`) and `select_then_read_the_selection` (`specular-api/tests/api/verbs.rs`) |
| The shipped sidebar's rows, heads and `+` had no control names | `f67d119c` | `the_sidebar_shows_every_control…` asserts each listed id is marked; `run.sh --kit sidebar` passes |
| `specular --skill` said to write `"api": "1.5"` | `5a43fb1b` | read against the manual |
| The manual's check example, `control.press`, icon names, `URL`, overwriting | `837de6b4` | read against the code |

`run.sh --kit sidebar` under the default layout, before and after
`f67d119c`: 20 controls pressed from the models, then 14. The canvas rows
are now pressed where they are drawn. The 14 left are not drawn in this
layout: `sidebar.add` and `sidebar.head.canvases` (one project, so the
head is the project's name), the row menu's items (the menu mod), and the
Notes and Pages sections (off by default).

`control.press` reaches the app's modelled controls only; a mod's
`control` mark is read by a scripted window's `control NAME` step and by
nothing else. So an agent with only the installed app still cannot press
its own mod's button. The manual now says so.

Gate at `837de6b4`: fmt and clippy clean, 365 tests, 65 scenarios,
20 CLI cases, tsc exit 0. Optimized panels
(`cargo test -p specular-mods --release --locked --test panels`): 40
passed; sidebar median 0.28 ms, max 0.78 ms; highest median 0.51 ms and
highest single render 1.14 ms (dock); budgets 2 ms and 8 ms.

Found and not built: `mod check` could report an unknown icon name; no
test ties the manual's icon list to the `Icon` enum; a parser-only
argument key is not caught by the new help-text test.

## Third review (gpt-6.3-astra, over `3a7758fd..b2fe5095`)

Kept as `native/runs/agent-tasks/astra-second-review.md`. Verdict:
request changes. It accepts 13 of 33 boxes: the 11 ticked, plus steps 3
(compare contract surfaces) and 4 (ledger and routes), each with a note
the tick must carry. It rejects re-ticking the other four.

### Corrections this review forces on the sections above

- **Task 1's replay is an invalid measurement, not a PASS.**
  `fixture.md` requires an enforced filesystem boundary and
  `acceptance.md` (line 44, lines 503 to 509) makes a missing
  prerequisite an invalid measurement. The agent wrote
  `/tmp/origins-final.png` and kept its real `HOME`. The baseline
  `*.error` scan was also not run. What the replay did observe stands:
  ten rows each selecting their own id, the held-drag refusal and
  recovery, restart and restore, 0 hints. So both installed measurements
  are invalid; neither shows a behavioural failure of the submission.
- The replay had **17** scripted launches, not 18; all exited 0 on their
  own. The offline checker run is not a launch.
- The task agent's shell was limited to `specular`, `ls`, `grep` and
  `cat` by allow-list, but read-only commands the harness auto-allows
  also ran (`diff`, `find`) and so did one `rm` of its own screenshot.
  Its refused calls were five; they were not all writes to `/tmp`.
- `run.sh --kit sidebar` under the default layout went from **19 to 13**
  controls pressed from the models, plus one hover not found in each
  run; not 20 to 14.
- A mod's `control` mark is read by a scripted window's `control NAME`,
  hover and hold steps, not by `control NAME` alone.
- The step 0 box "rerun and held-back task" holds for the order of the
  runs only: task 4 ran once, last. Its submission's parent is
  `1a972a0f`, where `task-4-held-back/fixture.md` pins `db40c76d`; the
  agents for tasks 2 to 4 also inherited the orchestrating session's
  context, as task 1's first agent did.
- Step 0's "not captured" note says performance baselines need a release
  CEF build. Synthetic baselines do not (`native/README.md`, "Bench");
  they were simply not captured.
- Step 7's open performance box: the optimized panel tests also check
  idle, hover and camera invalidation, not budgets alone. The phase
  separation and matched workloads the box asks for are still absent.

### Failed attempts and detours in the task runs

Left out of "What the runs turned up":

- Task 3: an invalid step name (`mark before text`; mark names take no
  spaces); expected values read off deliberately failing `expect` lines;
  a broken comment wrap. Read and unrelated: `asset.rs`, the `text`
  builder in `place.rs`.
- Task 4: one broken `expect order` line and two wrong expected
  positions in its own scenario; a grep that matched the wrong lines.
  Read and unrelated: the `--gap` packing route, the `.canvas` number
  writer.
- Task 2 (both runs): checked `hit.rs` for label hit-testing; unrelated.

### Notes the two accepted ticks carry

- Step 3, compare: covers the three pilot contracts. The `CommandSpec`
  check compares argument names and the refusal of malformed values, not
  optionality or type text. The selection check exercises the API behind
  the CLI. Shipped examples were type-checked once by hand against old
  and new declarations; the tsc project holds fixtures only.
- Step 4, routes: legacy routes are classified with known internal
  consumers, the limits of each replacement and a retirement condition.
  External consumers are unknown. The registry check proves a named
  command exists, not that it is equivalent; no removal is approved.

### New defects it found, being fixed

`mod clone` can still reach a real profile (an answering app wins over an
explicit config override; a failed `/mods` falls back silently); the new
CLI case trusts the reported folder and deletes fixed names; a relative
config path resolves against the CLI; `--use` checks the layout's name
only; the wrappers inherit the resize trace; the sidebar test cannot see
swapped marks; guidance that overstates. Its merge blockers are the first
two.

### What cannot be repaired on this branch

- The installed task ran after the typed contracts, and the gate was not
  run before every commit. Both are history.
- A valid comparable study needs the protocol amended first: the frozen
  base `db40c76d` cannot run the scripted window at all (`1a972a0f`), so
  a compliant run needs a declared, repaired baseline, an enforced
  filesystem sandbox, and a new held-back task. That is a new study, not
  a replay.

## Round one after the third review (2026-12-13)

Three agents at once in one worktree, each running its checks before each
commit. Their gates overlapped (two transient failures from the shared
build folder), so the full gate was run again alone at the end.

| Finding or gap | Commit | Check |
|---|---|---|
| `mod clone` could reach a real profile | `9e29b75c` | five tests in `specular-cli/tests/mod_clone.rs` against a stand-in app; four fail on the old CLI |
| The CLI case trusted the reported folder and deleted fixed names | `e232ec0d` | case `mod_clone_writes_only_where_it_is_sure`; fails on the CLI of `b2fe5095` |
| The wrappers inherited `SPECULAR_*`; the offline clone made a shared session file | `733345ae` | a stub app that dumps its environment; a test that no session file appears |
| Route inventory stale | `2578a13d` | `routes.rs` |
| The CLI run's folder had a doubled slash under macOS's `TMPDIR` | `a86bcc59` | `run.sh --cli`: 19 of 20 before, 20 after |
| The sidebar test could not see swapped marks | `5b64a95b` | swapping two rows' marks fails it |
| `#rgb` text colour broke the sidebar; `#rgb` item colour broke watercolor | `8d6275ed` | `the_row_colours_take_every_hex_form`; two rows in the watercolor test |
| `mod check` passed an unknown icon and an understated `api` | `376a95bb` | `every_shipped_mod_names_real_icons_and_its_true_api`, `the_guide_lists_every_icon_by_name`; 15 shipped manifests raised |
| The ownership rule left out generated files and `lib/` | `d6107658` | read against `shipped.rs` and gpui-shell's `typings.rs` |
| A mod's own button could not be pressed from the CLI | `ae0ddddf`, `1db4016d` | `control_press_clicks_a_mod_mark_only_while_drawn_and_a_model_control_comes_first`; scenario `kit/mod-press`; by hand over HTTP against an isolated window |

`mod clone` now writes only where it is sure: into the running app's
home when the environment agrees or is silent; nowhere, with a refusal
naming both folders, when they disagree or the app's answer is unusable;
into the environment's home only when no app is running.

`control.press` on a name the app does not model clicks a mod's mark
where the window draws it, by GPUI's own dispatch (no posted OS event, no
activation, no pointer move). A mark under a dialog, overlay or held drag
is not pressable. While such a click is handled, the window's own
commands (`app.quit`, `app.settings`) are refused. Limits: the reply
returns before the click; only `Icon` and `Favicon` marks; a handler that
defers its work is outside the guard. The scenario was not run against
the old code.

The `api` check is a static scan of `mod.json` keys, names imported from
`"specular"`, and literal `run("…")` and `state("…")` names. It does not
see what a version added to arguments or fields, nor names built at
runtime.

Gate at `a86bcc59`, run alone: fmt and clippy clean, 374 tests,
65 scenarios, 20 CLI cases, tsc exit 0, `run.sh --kit sidebar
quit-at-rest` and `kit/mod-press` pass, the real error log not newer
than the run's marker.

## Round two after the third review (2026-12-13)

The four items still listed as issues to file, built instead.

| Item | Commit | Check |
|---|---|---|
| A sidebar block whose mod never loaded shows the shipped sidebar, with a notice | `38fff2e0`, `a2f4c4a8` | `a_sidebar_mod_that_never_loaded_shows_the_shipped_sidebar` (six steps), `a_block_drawn_with_the_shipped_sidebar_names_the_broken_mod_until_it_loads`, Kit scenarios `kit/sidebar-missing` and `kit/sidebar-broken` |
| The sidebar mod renames a canvas in its row | `22f98ced`, `ec68d897` | `tests/panels/sidebar_rename.rs`; Kit scenario `kit/sidebar-rename` under the mod and under `{"panel":"sidebar"}` |
| A scripted `wait` keeps wall-clock time | `576824a3` | a table test of `next_span`; not run across a real sleep |
| Headless uses the canvas block's real size; a model press keeps held modifiers | `dca0638b`, `367aa962` | `sidebar-rows` passes headless and in the Kit window with one expectation |

The fallback. A block is the sidebar when its id is `sidebar`, the rule
Command+B and the mods-off path already use. The stand-in is this build's
own compiled-in sidebar, written to `<mods>/.pristine/sidebar`, so a
shipped sidebar broken in place is covered too. Fixing the mod swaps it
in with no restart. Other blocks, overlays, `{"panel":"sidebar"}` and
mods-off are unchanged. No screenshot of the old behaviour was taken.

Inline rename. No new mod API: the mod draws the app's own name field
through `Field {control: row.rename}`, so Return, Escape, blur, the empty
and duplicate refusals and focus are the native panel's. The host draws a
canvas's name field as a bare input, where it drew the dock's address
pill. After Return, Escape or a click on the canvas, a canvas key reaches
the canvas, under both sidebars: this answers step 5 C's "focus after
rename". A window-only script step, `double-control NAME`, was added.
Left: the native panel does not draw its field when Rename is pressed
from the models in a scripted run.

The slow `wait`. Not occlusion, as guessed in "Task 1, replayed": the Mac
slept. `pmset -g log` has seven sleeps inside the working window's
65-minute dwell, 1188 s in all, against an overrun of 1122 s; a minimised
window keeps time (61 to 65 s for 60 s of waits, visible or minimised).
GPUI's timer uses a clock that stops in sleep. So the machine was not
being kept awake during this run, whatever "Step 0: the runs" assumed.

The 2 pt. The Kit window was right. Its canvas is the canvas block,
1596 by 996 in a 1600 by 1000 window under the default theme's padding;
headless kept the whole window. Headless now solves the layout after
opening and after each input step. `lens`, `reduced-motion` and
`item-view` carried the same mismatch and now expect the window's values.

Verification at `367aa962`, each run alone:

| Check | Result |
|---|---|
| fmt, clippy | clean |
| `cargo test --workspace` | 379 passed, 0 failed |
| `fixtures/scenarios/run.sh` | 65 passed |
| tsc on the type fixtures | exit 0 |
| `run.sh --cli` | 20 passed; the real error log not newer than the marker |
| `run.sh --kit` (all 65, default layout) | 63 passed; `tabs` and `page-properties` failed |
| `kit/mod-press`, `kit/sidebar-missing`, `kit/sidebar-broken`, `kit/sidebar-rename` | pass |
| `kit/sidebar-rename`, `sidebar`, `sidebar-rows` under `{"panel":"sidebar"}` | pass |
| optimized panels | 42 passed; sidebar median 0.27 ms, max 0.63 ms; dock median 0.52 ms, max 1.14 ms; budgets 2 ms and 8 ms |
| optimized toolbar | 5 passed |

`tabs` and `page-properties` are intermittent in the Kit window. Rerun
three times together: pass and pass, pass and fail, fail and pass.
`tabs` fails at `expect editing https://example.com/p1` (editing is
none); `page-properties` at `expect controls has menu.frame.none on`.
Both pass headless. A person was using the machine during these runs and
the Kit window floats; whether that, this branch or the base is the cause
is not established. Before this branch's headless fix the full Kit run
passed 58 of 65.

With these, the three builds the sidebar decisions asked for are done.
The deletion gate still waits on the checks a person must make (hover,
scrolling, VoiceOver, a 1x display) and on a release.

## Round three after the fourth review (2026-12-13)

The fourth review (`native/runs/agent-tasks/astra-third-review.md`, the
third run by Astra) asked for changes: five high and nine medium defects
in the features rounds one and two added, found by reading code. It kept
13 of 33 boxes and found no forbidden scope. Every claim it made that an
agent checked was accurate.

| Finding | Commits | What changed |
|---|---|---|
| H1, 6: a clone could still reach the real install | `d819a47f` | a discovery file named by `SPECULAR_DISCOVERY_FILE` with no app behind it refuses unless `SPECULAR_NATIVE_CONFIG_DIR` names the home; the app's folder must be a real `mods` directory; the probe makes no session file |
| M1: `--use` checked the wrong thing | `1a9e0bb7` | the app's layout must bind the clone at each block or overlay the CLI pointed at it |
| M8: wrappers | `cc668798` | fail closed when the run folder cannot be made; `TMPDIR` inside the run; CEF scripts set the error log (by reading, not run) |
| A4: type comparison | `451426d9` | `crates/specular-mods/tests/types/shipped.sh`, baseline 99 diagnostics; not in CI, it needs a build |
| M9: headless pixels | `fa15c7e8` | documented, not changed: headless matches the window on camera and geometry, not on pixels past the slot |
| H5: recovery folder | `e16087b8` | `.pristine/<name>` is removed, rewritten and read back each time; links refused |
| M4: stale recovery | `a397fd9c` | slot identity includes the stand-in; the source stamp hashes path, size and time; a save inside the throttle is kept |
| M5: stand-in before a usable sidebar | `71621234` | shipped props for the stand-in; a mod replaces it only after a first render out of sight that does not throw |
| M6: rename routes | `062eabf5` | the name control, the menu and double click run one operation; a focus request for a field that never draws expires |
| M7: api check | `0d58e4ff`, `50edde88` | scripts read as code through a small lexer, from `main.js` by import; table audited against history (`item.add` 1.0, bare `chat.new-thread` 1.2, about 15 entries added); raw `mod.json` keys; shipped test exact; `share` 1.14 to 1.15 |
| low: icons, `.error`, help | `316928eb`, `4a883ef9`, `ec2eee03` | malformed icons reported; a problem leaves an app-written `.error`; docs and help say when `mod check` exits 1 |
| weak tests, guidance | `70daf4cb`, `e67380eb` | stand-in scenarios fail when a row is not drawn; rename scenarios assert editing began; `.pristine/` and the set-aside rule stated |
| H2: a row pressing itself | `b69a8a67` | a mod's own `control.press` reaches model controls only; canvas rows stay named when the Canvases head is folded in a project layout |
| H3: lost or misdirected clicks | `33f769ac` | a queue of 8, then HTTP 429; each click bound to name, mod copy, occurrence and place; dropped and logged when the drawn marks changed |
| H4: guard | `457f4b9f` | a scoped guard held through the move back out |
| M2: reachability | `fe8fffb7` | a mark counts when painted, inside every clip and under nothing that blocks the mouse |
| M3: real drags | `a6d58b33` | no click while a button, a GPUI drag, a panel edge or a canvas press is held |
| finding 8, low | `11a46df5`, `9d736059`, `355470f6` | the manual states the limits; undo check added; a CLI case for an unknown name |
| intermittent Kit scenarios | `d4f33d02` | see below |

`ec2eee03` also carries another agent's `kit/view/field.rs` hunk and a
trace line, staged in the shared index when it was committed; `062eabf5`
removes the trace line. One agent amended its own commit once.

`control.press` on a name no panel model has, as it stands. It clicks a
mod's mark where the window draws it, by GPUI's own dispatch. A mark
counts while it is painted, its middle is inside every clip and nothing
that blocks the mouse covers it. GPUI cannot say which element takes a
click at a point, so a later sibling that takes clicks without blocking
the mouse, or a glyph with no clickable button, is listed though its
click lands elsewhere or nowhere. A name drawn twice is its frontmost
such mark. The reply returns when the press is taken; the click follows
after the next frame, one a frame, in order, and only while the window
draws exactly the marks the press was taken against and nothing is held.
Otherwise it is dropped and logged, and the caller is not told. A mod's
own `control.press` never clicks a mark. This replaces the wording under
"Round one after the third review".

The intermittent Kit scenarios. Measured on this branch before the fix:
`tabs` failed 5 of 10, `page-properties` 3 of 10, the app active at every
step of every failing run. Cause: each scripted step waited a fixed
160 ms and the next ran whether or not the window had drawn; the wait
predates this branch. A step now also waits for its input to leave the
queue and for a draw. A second cause is not fixed: when another app
becomes active mid-run, a posted click sometimes does nothing; a failing
run now prints how many steps ran that way. A Kit run needs the app to
stay active. The base revision was not built to compare (disk).

Verification at `355470f6`, one agent alone in the checkout:

| Check | Result |
|---|---|
| fmt, clippy | clean |
| `cargo test --workspace` | pass |
| `fixtures/scenarios/run.sh` | 65 passed |
| `run.sh --cli` | 20 passed; the real error log not newer than the marker |
| tsc on the type fixtures | exit 0 |
| any `run.sh --kit` scenario | not run: the screen was locked from about 13:58 |

Unverified until a window run: the timing fix (10 runs each of `tabs`
and `page-properties`), the click delivery in `kit/mod-press`, the
wrapper around every mod view, the held-input checks other than a GPUI
drag, and the changed sidebar scenarios. Tests named in the agents'
reports that were not run against the old code:
`the_stand_in_stays_until_the_mod_draws`, the queue and binding tests
(new API), the CLI case.

## Round four after the fifth review (2026-12-13)

The fifth review (`native/runs/agent-tasks/astra-fourth-review.md`)
asked for changes again. It found four of its five high findings
resolved, one high and five medium defects left, no forbidden scope and
no change to the 13 ticked boxes. It also corrected two claims in the
section above, restated here.

| Finding | Commits | What changed |
|---|---|---|
| a queued click could reach a reloaded mod | `404145a7` | a mark's owner is its copy and the view's entity id; reachability and delivery use one point |
| the settle wait accepted failure | `e91f8580` | needs a frame begun after the input to finish painting; every timeout is printed and counted; a timeout does not fail the step |
| rename routes | `e6e20e3f` | every route in both sidebars runs `BeginRename`; it shows the sidebar and unfolds the head and the project, or refuses; the request names the canvas |
| Kit focus could not be asserted | `8a8bd4e7` | window-only `expect editing-in FIELD [TEXT]`, used in `kit/sidebar-rename` |
| queue, held-button and trial-focus tests | `02180f3a` | two presses through the real queue; the button state is passed in; a copy drawn out of sight takes no focus |
| legacy `--use` | `6ebc1e14`, `acdfe732` | the CLI reads a region-shaped layout as the app does, pinned by a test against the app's parser (dev dependency only) |
| props fix did not recover a failed sidebar | `8f6f43b1`, `4f548b5a` | a failed copy retries when its props change; the window redraws for any trial; the source stamp hashes contents up to a budget |
| api check on valid older mods | `9b66287a` | shadowed names are not counted; a doubtful stretch warns and does not spread; `?.(` is seen |
| claims and tests | `20bc2902` | `shipped.sh` compares file, code and count with a baseline; the CLI case claims only the refusal; `AGENTS.md` agrees with the I/O rule; linked `mods/` and `layouts/` refused; test files split |

Corrections to the section above. The rename routes were not unified by
`062eabf5`: the app's own sidebar still handled double click and the
menu apart, until `e6e20e3f`. The cause given for the intermittent Kit
scenarios is a plausible mechanism, not an established one: whether the
fixed 160 ms wait was the cause, and whether `d4f33d02` or `e91f8580`
removes the failures, is unverified, since no window run has followed
either.

History. `02180f3a` carries the other agent's staged test-file moves, so
between it and `20bc2902` the tree had no `set` tests. `6ebc1e14` made
the CLI depend on `specular-interact` and failed the layer test until
`acdfe732`. `e6e20e3f` alone fails two test lints, fixed in `02180f3a`.

Verification at `acdfe732`, one agent alone: fmt and clippy clean;
`cargo test --workspace` passes; `run.sh` 65; `run.sh --cli` 20, the real
error log not newer than the marker; tsc exit 0; `shipped.sh` 99 as the
baseline. No `run.sh --kit` scenario: the screen was still locked. The
`run.sh --cef` temp change was made by reading and never run.

Owed in a window, the machine left alone: all 65 under `--kit`; `tabs`
and `page-properties` ten times each; `kit/mod-press`,
`kit/sidebar-missing`, `kit/sidebar-broken` with their seeds;
`kit/sidebar-rename` and `sidebar` under both sidebars.

## Round five after the sixth review (2026-12-13)

The sixth review (`native/runs/agent-tasks/astra-fifth-review.md`) asked
for changes, found no high-severity defect, and named two blockers
apart from the owed window runs: a false hard error in `mod check`, and
a rename scenario whose expectation could not hold. It called the rest
follow-up. All of it was taken.

| Finding | Commit | What changed |
|---|---|---|
| a shadowing declarator read as a use | `2f2fc7d0` | a name or pattern after a comma is traced to its `let`, `const` or `var`; an expression-bodied arrow's scope ends where JavaScript ends the statement |
| the rename scenario expected a switch | `42f8778f` | after Escape the canvas is still Plans; the script then switches; it ends with `undo-to-start`. Reasoned, not run |
| `Composer` could take focus out of sight | `5d3354b6` | it waits until drawn in sight, as `Field` does |
| the type comparison hid a substitution | `1e4da507` | one baseline line per file, code and message |
| a props fix during settlement was lost | `d1703006` | a failed trial keeps the props its render had |
| source stamp | `02b7d037` | regular files only, not followed, bytes bounded, paths relative to the mod |
| staging file, lost layout update, `.error` links | `b62cc76e` | `create_new`, a recheck of the layout before it is replaced, links replaced not followed |
| a focused name field on a moved row | `4631d7f9` | ended as Escape ends it; no Kit-side test |
| `drawn()`, the quit summary, wording | `bd754fdd`, `a4999594`, `bf340e67` | |
| per-frame hit tests | `5be7be8f` | a debug timing line only; no sound way to skip frames was found, and nothing was measured |

`kit/view/field.rs` is 413 lines and `specular-mods/src/set.rs` 404.

Verification at `5be7be8f`, run alone: fmt and clippy clean;
`cargo test --workspace` 423 passed, 0 failed; `run.sh` 65; `run.sh --cli`
20, the real error log not newer than the marker; tsc exit 0;
`shipped.sh` 99 as the baseline. No `run.sh --kit` scenario: the screen
is still locked. The list owed is the one under round four.

## Round six after the seventh review (2026-12-13)

The seventh review (`native/runs/agent-tasks/astra-sixth-review.md`)
blocked on one thing: the scope tracking added in `2f2fc7d0` still read
some valid JavaScript as a use of the import, a third round of the same
kind of error. It found the rest sound or fit for follow-up.

`714792c0` replaces the approach. The check no longer tracks scopes. A
use of a name imported from `specular` is a problem only when every
other occurrence of that name in the file is a call or a member read.
Any other occurrence (a parameter, a declaration, a pattern, an object
key, an argument) makes every use through that name in that file a
warning, which never changes the exit status. So a local binding cannot
cause a false error; some true ones become warnings, among them a real
use of the import after a local scope of the same name. This replaces
the description of `2f2fc7d0` under round five. `lint/` went from 1609
to 1252 lines. Run by hand on scratch mods declaring 1.2: the two
examples from the review exit 0 with a warning; a plain
`state("projects")` exits 1. Every shipped mod passes with no warning.

`648bf4cc`: `kit/view/field.rs` is 376 lines (`set.rs` stays at 404);
`kit/mod-press`, `kit/sidebar-broken` and `kit/sidebar-missing` end with
`undo-to-start`, reasoned and not run.

Verification at `648bf4cc`, run alone: fmt and clippy clean;
`cargo test --workspace` 423 passed; `run.sh` 65; tsc exit 0. No
`run.sh --kit` scenario: the screen is still locked.

Follow-ups the review named and this branch leaves: two clones at once
sharing one staging name; a rename begun on a row that replaced another
before the window redrew; a `Composer` autofocus flag kept across a
hidden construction; containment of malformed mod names in error-file
paths (older than this branch); the cost of per-frame hit tests,
unmeasured.

## Round seven after the eighth review (2026-12-13)

The eighth review blocked on one defect in the same check: the first
string after `state(` was taken as the key though it was only part of
the argument, as in `...state("projects" in o ? a : b)`.

`5913eb6f`: a literal counts as a key or command only when it is the
whole argument, so `)` or `,` follows it. A computed argument is not
counted at all. The import's name after `let`, `const`, `var` or `class`
is a binding, and so is a name whose `(` starts a later line. A `\`
escape in a name makes every use in that file a warning. Four more false
errors found by probing were fixed with it: a joiner inside a name, a
`/` after `default` or `extends`, a `/` after a member named like a
keyword, and a `/` after `of`.

This corrects round six. A local binding written as a plain name cannot
cause a false error: every way a script can bind the import writes its
name somewhere other than a same-line call or member read. Some true
uses become warnings, and a computed argument is not judged. What can
still be wrong: a regex or a division the lexer misreads without doubt
(no example known), and a use in dead code, which counts by design.

The final review found the claim above too strong. The lexer ends a `//`
comment only at a line feed. JavaScript also ends one at a carriage
return, U+2028 and U+2029, so a `const state = ...` after one of those
can be read as comment text and a later local `state("projects")` taken
for the import. Low, older than this branch, not fixed. The manual's
section on line breaks and escapes says more than the code does for
namespace member calls and optional calls.

Verification at `5913eb6f`: fmt and clippy clean; `cargo test
--workspace` passes; `run.sh` 65; the review's example run by hand exits
0 with no problem line. `957ad0d3` after it changes a comment.

## The stacked branch (2026-12-13 and 14)

`claude/agent-ready-483` is PR 486. This section is on
`claude/agent-ready-483-rest`, PR 487, stacked on it.

Real-window runs, owed since round two, at `05291dd8` with the screen
unlocked and a person using the machine:

| Run | Result |
|---|---|
| `run.sh --kit`, all 65 | 65 passed |
| `kit/mod-press`, `kit/sidebar-missing`, `kit/sidebar-broken` | pass |
| `kit/sidebar-rename` under the mod and under `{"panel":"sidebar"}` | pass |
| `sidebar`, `sidebar-rows` under `{"panel":"sidebar"}` | pass |
| `tabs` and `page-properties`, ten times each | `tabs` 8 of 10, `page-properties` 9 of 10 |

Before `d4f33d02` the same repeat failed 5 and 3 of 10 with the app
active at every step. Each of the three failing runs here reported steps
run while another app was active, and no passing run did. That fits the
second cause, a posted click doing nothing when the app is not active,
and does not prove the first is gone: a repeat with the machine left
alone has not been run.

The settle wait times out often: 240 times across the ten repeats (233
in nineteen run summaries and 7 in the eighth `page-properties` log,
which has no final summary, so that run's pass rests on the exit status
seen at the time and not on a kept file; an earlier count of 179 here
was wrong), all
"no frame begun after the input was painted", 93 in one run. A timeout
does not fail a step, so results stand, but the wait asks for a frame
the window often does not draw. Not fixed.

Boxes worked on this branch:

| Box | Commits | What closes it |
|---|---|---|
| 48 | `05291dd8` | `cpu::every_scenario_on_the_cpu_lane` over a surface type with no values; `cpu::a_wrong_expect_fails_the_cpu_lane`; `cpu::the_cpu_lane_passes_with_no_adapter_to_be_had` under `sandbox-exec`; both lanes compared after every step in `every_headless_scenario_passes`; a CI step. 43 of 65 scripts run to the end; 22 need the GPU text pass or an image and are reported unavailable |
| 49 | `05291dd8` | `run.sh` prints `unavailable: <suite>: <reason>` and exits 3; `unavailable::a_suite_that_cannot_run_here_is_unavailable_not_passed`; the table "Which suites need what" in the scenarios README. No accessibility check exists and nothing drives a real input method |
| 67 | `95d779c1` | `tests/contract.rs` (declared names equal the registry; refusals reach the mod with why; accepted, applied, done; a mod of each revision 1.0 to 1.15), `tests/types/versions.js`, new rows in `check.js` |
| 68 | `a83afe48` | `tests/inventory.rs` held to `tests/inventory.txt`; `scripts/mod-audit.sh` |
| 69 | `01fc9a5e` | `tests/set/lifecycle.rs`, `specular-interact/tests/it/mod_lifecycle.rs` |
| 78 | `2ed765a2` | a table, `docs/agents/recurring-mistakes.md`. A table does not close a box under the issue's rule; left open |

Found by box 67: `shape.set` was missing from `CommandName` in
`specular.d.ts`, so a mod calling it failed its type check, and the
shipped `star` mod's error sat in the baseline as accepted. Fixed; the
baseline is 98.

Open for the owner, from box 67: ADR 0055 decides that a break is a new
generation. It does not decide how long a generation is supported, whether
one app runs two, how a retirement is announced, or whether a stricter
type is a break.

Not verified: CI has not run the new step or the Linux job; the Linux job
is marked experimental because nothing builds the shell on Linux.
`01fc9a5e` carries the other agent's staged rename of
`tests/scenarios.rs`, the fourth such case.

Study 2 (`c8437d89`): `native/fixtures/agent-tasks/PROTOCOL.md`, a
Seatbelt profile and harness, and a new held-back task 5. The sandbox
self-test passes 54 probes; the task 5 evaluator passes the reference
good submission and fails the reference bad one. Tasks 1 to 3 were not
run by the owner's choice (task 1 would repeat a result already seen;
2 and 3 need about 30 GB each). Task 4 is retired.

## Study 2, task 5, run `t5-b` (2026-12-14)

One run, the new held-back task, under the Seatbelt sandbox. Kept
locally at `native/runs/study2/t5-b/`, not in git.

The run: Claude Code 2.1.346, Opus, a clean start, 3 min 19 s, 57 tool
calls, 0 hints. The transcript audit, once it could read the transcript,
found no closed path read, no research outside the study, no sandbox
refusal and no MCP server. A first run folder, `t5-a`, got only a failed
sign-in smoke test (the token file held a line break) and was torn down;
no attempt was made in it.

The verdict is not clean, and here is exactly why.

| Evaluation | Result | What happened |
|---|---|---|
| first | 15 of 15 checks pass; reported INVALID | `audit.py` stopped on a string message, so the transcript read as unreadable. A script defect, fixed in `32e5b990` |
| second | fail at "two bubbles placed by name" | the first evaluation had added two bubbles to the submitted space; the evaluator is not safe to repeat |
| third, over the restored submission | 10 pass, 5 fail | the five rows that need a click or key to reach the window failed while a person used another app: `control.press` answered ok and nothing moved |

So the submission passed every acceptance check once, with the audit
that makes a run valid produced separately afterwards, and the checks
did not repeat. Read it as: the agent very likely solved the task; the
evaluator is not yet reliable enough to say so on its own. A repeat with
the machine left alone would settle it. Two rules changed after the run
and are stated as amendments in `PROTOCOL.md`: built-in plugins do not
invalidate, and the audit fix.

What the agent reported, unprompted: the running app did not load its
new mod, and it was not allowed to restart the app, so it never saw the
shape, the button or the key work. It wrote the mod from the manual and
the checks passed after a restart. That is a finding for box 60: either
a new mod that declares a shape needs a restart, or the agent could not
tell that it had loaded. Not investigated.

Boxes: this is one valid-procedure attempt toward 33 and 34, with a
verdict a reviewer may not accept. 59 and 60 are untouched.

## The final review, both branches (2026-12-14)

One review over `9b64a8c2..eee5e762` and `eee5e762..7ba868a2`. The
report is kept locally at
`native/runs/agent-tasks/astra-final-both-prs.md`.

PR 486: the seventh review's blocker is resolved; no new defect; ok to
merge. PR 487: two blockers, both fixed.

| Blocker | Fix |
|---|---|
| `tests/scenarios/cpu.rs` took a folder from `CPU_LANE_OUT` and removed folders under it, so a path in the environment could delete outside the test's temp root | `cf24e553`: the variable is a marker and both folder names are fixed in code. Shown by a run with the old variable set to a folder holding sentinel files, which were left alone |
| the study evaluator ran a submission's code outside the sandbox (the offline mod check, git on the solver's checkout) and let evaluated code write files the evaluator later sourced | `813589eb`: each role writes only its own area; `run.meta` and `state.env` are parsed, never sourced; git runs in the sandbox from an evaluator-owned repository with hooks and fsmonitor off; the offline check runs confined. The self-test has 74 probes, 20 new |

Gate at `813589eb`, run alone: fmt and clippy clean; `cargo test
--workspace` 438 passed, 0 failed; `run.sh` 65 passed; the sandbox
self-test all pass. Not verified: no window was opened after the fix, so
an app window running under the narrowed profile, the full evaluator and
its self-test have not been run since.

Left as follow-ups, the reviewer's own ranking:

- The task 5 evaluator changes the space it judges, counts every bubble
  and carries on after a failed step. The task 1 hand-run steps read
  baseline files from the wrong folder.
- `run.sh` reports "no GPU adapter" for any GPU start failure, and does
  not report the CLI and two auxiliary CEF checks as unavailable. Box 49
  stays open on this.
- The lifecycle tests inject a catalog; nothing proves the running app
  picks up a new mod. It does not: the watcher refreshes mods it already
  knows, and a new one waits for a rescan. That is what the study agent
  met. A product defect older than this branch; box 69 stays open on it.
- The transcript audit drops malformed lines and matches closed paths by
  substring. The study token is briefly in the launcher's argument list.
- `tests/inventory.rs` rewrites its snapshot when `UPDATE_INVENTORY=0`.
- The optimized toolbar test fails its 8 ms budget in CI on both
  branches (8.6 and 11.8 ms) and on `rust-native` at `db40c76d` (8.1 ms).

Boxes after the review: 48, 67 and 68 accepted with notes; 49, 69 and 78
rejected; 33 and 34 open, with `t5-b` counted as one attempt with no
hints and an inconclusive score. 16 of 33.
