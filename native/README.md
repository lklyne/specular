# native/: Specular in Rust

Specular as one Rust process. It replaced the Electron app, which was
deleted (its source is in git history at `bc5253fa`). It opens the same space
folders and `.canvas` files that app did, hosts pages through CEF offscreen
rendering, and answers the same HTTP routes, so the `specular` CLI drives it.

It started as a spike that measured a Rust and CEF shell against Electron.
That question is answered, and the measurement tools are still here (see
"Bench"). Everything since is the rebuild, done in about a day by agents and
checked almost entirely by script. Read these before trusting any of it:

- [`docs/plans/rust-native-rebuild-handoff.md`](../docs/plans/rust-native-rebuild-handoff.md):
  what works, what no person has checked, known bugs and open decisions.
- [`docs/plans/rust-native-rebuild.md`](../docs/plans/rust-native-rebuild.md):
  the plan, with a status table for every task.
- [`docs/plans/rust-native-rebuild-log.md`](../docs/plans/rust-native-rebuild-log.md):
  the run log, one entry a task.
- [`CLAUDE.md`](CLAUDE.md): how to add a feature and write its test.
- ADRs [0039](../docs/adr/0039-rust-canvas-render-stack.md) to
  [0044](../docs/adr/0044-ui-as-pure-models-with-replaceable-renderers.md):
  the decisions that are hard to reverse.

macOS on Apple Silicon is the only platform anything has run on. The GPUI
Kit shell and the menus are macOS only.

## The shape

```
Event -> update(&mut App, Event) -> Vec<Effect>     no I/O
         view(&App, viewport, &ViewCache) -> Scene  no GPU
         render(&Scene)                             wgpu
```

`update` is the only thing that changes the app. Anything outside it, such as
a file write or a page host, is an `Effect` the shell runs. That is why the
tests and the headless modes below need no window.

## Crates

| Crate | Kind | Owns |
|---|---|---|
| `specular-core` | lib | Camera math, the f32 `Point`, `Size` and `Rect`, the page model, the `PageSource` and `PageFrame` contracts, the input model, the text-measure trait, the synthetic page source, the locator scoring for interaction sync |
| `specular-doc` | lib | The typed `Document`: entities, edges, annotations, `Command`s with inverses, `History`, and the `.canvas` reader and writer |
| `specular-agent` | lib | The agent thread model: the `Threads` store, the thread files' shape, the prompts, the `claude` stream parser, repo bindings. Pure |
| `specular-sync` | lib | `CanvasSync`, a yrs mirror of one canvas's `Document` (ADR 0048): local commands out as yrs updates, peers' updates in as commands, and undo that reverts only local edits. Pure |
| `specular-interact` | lib | `App`, `Session`, `Space`, `Event`, `Effect`, `Action`, `Tool`, `Gesture`, hit-test, `update`, the text editor, the key binding table, and every panel model (toolbar, dock, sidebar, menus, chat, settings, first run) |
| `specular-scene` | lib | The `Scene` display list, `view` with one module a kind, the markdown parser, and the panel glyphs as SVG for the Kit |
| `specular-api` | lib | The HTTP API with the socket taken off: a request and `&App` in, a read answer or an `Event::Api` out. Also the per-page CDP routing, and the JSON both ends share (`wire.rs`) |
| `specular-cli` | bin | The `specular` command (binary `specular-cli`, linked onto the `PATH` as `specular`): every verb is one or two requests to the running app's API. Its end-to-end runs are `fixtures/scenarios/cli/run.sh` |
| `specular-compositor` | lib | The wgpu renderer. Draws a `Scene` over the dot grid in one 4x multisampled pass: page textures, SDF shapes, glyphon text, lyon paths. Imports page IOSurfaces with no copy on macOS. Implements the text measure |
| `specular-prism` | lib | The Prism, the thread avatar, rendered on wgpu from three's own WGSL at parity with the web build (ADR 0047). Depends on wgpu alone |
| `specular-cef` | lib | The CEF offscreen `PageSource` (feature `cef`) and the CEF-free helpers it is built from. See [`crates/specular-cef/README.md`](crates/specular-cef/README.md) |
| `specular-cef-helper` | bin | The executable inside each `Helper*.app`: loads the CEF framework and runs one Chromium child process. Depends on `cef` alone |
| `specular-web` | cdylib + rlib | The view-and-comment web viewer (ADR 0049): a published canvas drawn by the compositor in a browser. Its rules (`Viewer`) are tested natively; the browser half builds only for wasm32 |
| `specular-shell` | lib + bin | The library is `Runtime`, which owns the `App` and runs every effect: page hosts, space files, images, Documents, clipboard, the HTTP and CDP servers, the agent runner. Also the command line, the headless `--snapshot` and `--script` modes (a `Runtime` over an offscreen window) and `--bench`. The binary `specular` (`src/kit/`, ADR 0040) is the GPUI Kit window: the Kit draws the chrome (tab row, toolbar, dock), sidebar, menus, settings, first run and the chat panel from the models, and the compositor draws the canvas in a view under GPUI's |
| `specular-mods` | lib | The mod host (ADR 0055): mods (`mod.json` + `main.js`) run by `gpui-shell`, the `specular` host module and its host components (`Icon`, `Zoom`, `ToolOptions`), which keys each mod read, the `ModSet` a layout names, and the shipped mods with their guide and `specular.d.ts` (`mods/`), written into `<app home>/mods/` on every start. Builds and tests headless on any OS; the Kit window hosts it from `src/kit/mods.rs` |
| `specular-mod-check` | bin | `specular mod check <dir> [--state fixture.json]`: loads a mod on GPUI's test platform against a state fixture and prints its tree, the commands it ran and its console. Its own crate so GPUI's `test-support` stays out of the app and the CLI |
| `specular-bench` | lib + bin | Gesture profiles, frame stats, per-frame work times, process-tree memory and `assemble`. See [`crates/specular-bench/README.md`](crates/specular-bench/README.md) |
| `specular-testkit` | lib, dev only | `TestApp`, snapshot macros and entity builders for tests |

### Dependency direction

As the manifests have it, each crate depending only on crates to its left:

```
doc  <-  sync
core, doc, agent, sync  <-  interact  <-  scene  <-  compositor
                                      \-  api    <-  cli
interact, scene, doc  <-  mods  <-  mod-check
core  <-  cef, bench
core, doc, interact, scene, compositor  <-  web
everything above but sync, cli, mod-check and web  <-  shell  ->  prism
```

- `core`, `doc` and `agent` depend on no other crate here. `sync` depends
  on `doc` alone.
- `interact` depends on `doc`, `core`, `agent` and `sync`. `scene` and
  `api` each depend on `interact`, `doc` and `core`.
- `compositor` depends on `scene` and `core`. It names `doc` and `interact`
  only in its tests.
- `cli` depends on `api` alone, for the JSON both ends share.
- `shell` depends on all of the above except `sync` (it reaches it through
  `interact`), `cli`, `mod-check`, `web` and the testkit, and on `prism`,
  which depends on no other crate here.
- `mods` depends on `interact`, `scene` and `doc`, with `gpui-shell`;
  `mod-check` on `mods`. Only the Kit window (macOS) links `mods` into the
  shell.
- `web` depends on `interact`, `doc` and `core`, and on `scene` and
  `compositor` only when built for wasm32.
- `cef-helper` depends on no crate here, only on `cef`.
- `testkit` depends on `core`, `doc`, `interact` and `scene`; every crate
  that uses it names it only in its tests.
- `core`, `doc`, `agent`, `sync`, `interact`, `scene` and `api` have no
  GPU, window, CEF or file I/O.

Two things differ from the plan's diagram. There is no `specular-ui` or
`specular-render` crate: panel models live in `interact`, the Kit draws
them, and the renderer kept the name `specular-compositor`. And the shell
is one crate: the runtime is its library and the window its binary.

## Build and gate

```sh
cd native
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

This needs no CEF and no window. The compositor's GPU tests skip with a
message when there is no wgpu adapter, and the text tests need a system font.

The default build hosts synthetic pages, which are animated stand-ins. Real
pages need the `cef` feature and an app bundle:

```sh
export CEF_PATH="$HOME/.local/share/cef"   # the first build downloads about 300 MB here
cargo build -p specular-shell --features cef
crates/specular-cef/scripts/bundle-macos.sh debug specular
"target/debug/specular.app/Contents/MacOS/specular" fixtures/input.canvas
```

CEF only runs from the `.app` layout. Run the inner binary directly so stdout, stderr
and the arguments are kept, and bundle again after every rebuild, because the
bundle holds copies.

To type-check the CEF code without downloading CEF:

```sh
cargo clippy --workspace --all-targets --features specular-shell/cef,specular-cef/cef-dox -- -D warnings
```

## Run

Touch pages on CEF (see `specular-interact/src/flick.rs` for fling and
overscroll): Chromium drops synthetic mouse moves in its mouse-to-touch
emulator unless a real event comes between them, so touch pages get real
touch events (`send_touch_event`) and that emulation is off. Device
emulation overrides stick only when sent during a navigation, so they are
sent again on every main-frame load, and a phone page's first load is
issued twice to carry the mobile user agent. `Emulation.setDeviceMetricsOverride`
changes `devicePixelRatio`, not the texture's scale. Reproduce touch
behaviour with the `swipe DX DY MS [LATE]` script step in a windowed debug
bundle; headless runs are too slow to flick.

```sh
cargo run -p specular-shell -- [OPTIONS] [FOLDER | FILE.canvas]   # binary `specular`
```

`specular` is the app: Kit toolbar, sidebar, settings, the chat panel. The
window is macOS only; `--snapshot` and `--script` run anywhere. `--help`
prints the whole command line, `--bench` included.

| Flag | What it does |
|---|---|
| `FOLDER` | Open the folder as the space. A folder with no canvas gets the starter space |
| `FILE.canvas` | Open the file's folder as the space and show that file |
| `--space user\|scratch\|PATH` | See "Which space opens" |
| `--pages N` | A demo grid of N pages and no space (default 9, not with a path) |
| `--source synthetic\|cef` | Page backend. Default is `cef` when built with the feature |
| `--window WxH` | Window size in logical pixels |
| `--paint-policy electron-lod\|full-rate` | Page frame-rate and texture-scale tiers. Default is Electron's |
| `--chrome on\|off` | `off` draws no page borders, selection or comments. Keys and gestures still act |
| `--annotations N` | Seed N page-bound comments for a bench run |
| `--snapshot`, `--script` and their options | See "Snapshot and script" |
| `--bench` and its options | See "Bench" |

### Which space opens

Your real space is opt-in, because autosave writes into whatever is open.

- **A path wins.** `FOLDER`, `FILE.canvas` or `--space PATH`.
- **`--space scratch`** opens the scratch space: a copy of the starter space
  in this app's data folder, kept between launches. The title reads
  `Welcome (scratch space)`.
- **`--space user`** opens the space the Electron app has in Settings
  (`spacePath` in its `preferences.json`, read and never written), else the
  folder last chosen in this app. It is refused together with a path.
- **With none of those**, `specular` opens the folder you chose in it, and
  shows the first-run view when there is none or the folder is gone.
- A `--bench`, `--snapshot`, `--script`, `--pages` or `--annotations` run
  opens no space. It shows one document and writes nothing.

The data folder is `~/Library/Application Support/Specular Native`.
`SPECULAR_NATIVE_CONFIG_DIR` moves it, which is how to try things without
touching your own preferences. Opening `fixtures/x.canvas` in a window makes
`fixtures/.specular/`, so copy a fixture out before opening it.

Do not run this app and the Electron app on one space at the same time. Each
rewrites the canvas index in `.specular/`.

### Driving it from outside

The running app answers the Electron app's HTTP routes. It takes port 29979
and `~/.specular/specular-mcp.json` unless an Electron app already has them.
Then it binds another port, writes `~/.specular/specular-native-mcp.json`,
and logs the `SPECULAR_DISCOVERY_FILE=` to pass the CLI. Started first, it
holds 29979 and the Electron app then starts with no API. A bench run and a
headless run start no server.

## Snapshot and script

`specular` draws a canvas into a PNG with no window, on the real GPU.
Nothing else is written.

```sh
cargo run -p specular-shell -- --snapshot out.png fixtures/kitchen-sink.canvas
cargo run -p specular-shell -- --snapshot out.png --snapshot-size 1200x800 \
    --snapshot-camera -400,-900,2 --snapshot-scale 2 FILE.canvas
cargo run -p specular-shell -- --script steps.txt FILE.canvas
```

- The camera is `fit` (the default) or `x,y,zoom`, with the pan in screen
  pixels.
- A script is one step a line: `click x y`, `drag x1 y1 x2 y2`, `key cmd+z`,
  `type some text`, `tool shape`, `control shape.color`, `snapshot out.png`,
  `save out.canvas` and more, and `expect ..` lines that check the state
  and the saved canvas. The same file runs in the GPUI window. A script
  that names its canvas on its first line needs no `FILE.canvas`.
  [`CLAUDE.md`](CLAUDE.md), "Looking at what it draws", has the whole list,
  and [`fixtures/scenarios/README.md`](fixtures/scenarios/README.md) the
  checks.
- No panels are drawn: a `control NAME` step presses the control from the
  models.
- Pages are synthetic unless the bundled binary is run with `--source cef`.
  Then the real pages load first and a script's input reaches an entered
  page.
- The clipboard and new Documents are kept in memory, and the clock moves
  only on `wait`, so a script draws the same frames every run.
- The scenario tests also run scripts on a CPU lane with no GPU adapter
  and no window (`cargo test -p specular-shell --test scenarios cpu_lane`):
  `snapshot` steps run without their pixels, and a script that reaches a
  Document or an image is reported unavailable there. Where there is an
  adapter the two lanes are compared step by step.
  [`fixtures/scenarios/README.md`](fixtures/scenarios/README.md) has which
  suite needs a GPU, a display or CEF, and how each says it could not run.

The GPUI window runs the same scripts with real `NSEvent`s:
`SPECULAR_SHELL_SCRIPT_FILE=steps.txt` runs a file and quits at its end,
and `SPECULAR_SHELL_SCRIPT="wait 2000; click 587 58; shot /tmp/a.png; quit"`
runs steps inline. Window-only steps (`resize`, `keycode`, `menu-choose`
...) run there and are skipped headless. Set `SPECULAR_FLOAT_WINDOW=1`
with it. A covered window, a locked screen or a sleeping display draws
nothing, and the capture then looks like blank pages.

## Fixtures and scenarios

- `fixtures/kitchen-sink.canvas`: every kind in every style, with edges,
  comments, a Document and an image. Snapshot it after any change to
  `specular-scene` or `specular-compositor` and look at the PNG.
- `fixtures/input.canvas`: one page that flips its background on a press,
  with a `<select>` and a text input. For input, popup and IME checks.
- `fixtures/pages.canvas`: real pages beside stickies, for the CEF scenario.
- `fixtures/static-9`, `static-20`, `static-40`, `animated-20`: the spike's
  bench canvases.
- `fixtures/bench/`: canvases that each load one part of the renderer (500
  and 2,000 stickies, 300 drawings, 200 edges, 50 Documents, `mixed`), with
  `generate.py` and the run scripts.
- `fixtures/scenarios/`: whole sessions as scripts, one user flow a file,
  each checking state with `expect` lines and ending with `undo-to-start`.
  `run.sh` runs them headless (the default), `--kit` in the GPUI window,
  `--cef` on real pages and `--cli` the CLI end to end, into
  `runs/scenarios/<mode>/`, one pass or fail line each. `cargo test
  --workspace` runs the headless ones too. The
  [README there](fixtures/scenarios/README.md) lists each session.
- `fixtures/scenarios/cef/`: the real-page suite for `run.sh --cef`, which
  needs the bundled debug CEF app: `pages.txt` (comments and scroll),
  `sync.txt` (a sync set of two widths, against a web server run.sh starts)
  and `cli-pages.sh` (every browse verb of the CLI against two pages).
- `fixtures/scenarios/app/first-run.sh`: the first run of the release bundle
  on a throwaway home folder.

`runs/` is where all of these write. It is not in git.

## Bench

`--bench` runs in the window, or headless with `--bench-target headless`. Each profile prints one JSON line with frame stats and a `work` object: milliseconds a frame in update, view, cull,
shaping, batching, tessellation, build, glyphs, upload and submit, and the
most items, batches, draw calls, glyphs and triangles one frame drew.

```
specular --bench all|slow-pan,slow-zoom,idle [--bench-target window|headless]
         [--bench-duration-ms N] [--warmup-ms N] [--window WxH] FILE.canvas
```

- `--bench-target headless` draws into a texture with no vsync and times each
  frame until the GPU is done. Its frame intervals mean nothing. Read `work`.
- `idle` is a seventh profile, run only when named. In a window it should
  report `framesDrawn: 0`.
- `fixtures/bench/run.sh LABEL headless|window synthetic|cef`
  runs pan, zoom and idle over the bench canvases into `runs/perf/LABEL/`
  and prints a table. `idle.py` is a 30 second idle run with the process tree's CPU.
  `memory.py` prints the tree's footprint by kind of process.
- Synthetic pages upload on the CPU and always animate. Their numbers are
  not the real cost, and a canvas with them is never idle.

For numbers worth keeping, use a release build with CEF on a quiet machine:
power connected, display awake, window uncovered, nothing else building. A
build running elsewhere doubles the numbers.

```sh
cargo build --release -p specular-bench
cargo build --release -p specular-shell --features cef
crates/specular-cef/scripts/bundle-macos.sh release
APP="$PWD/target/release/specular.app/Contents/MacOS/specular"
BENCH="$PWD/target/release/specular-bench"
"$APP" --pages 4 --bench slow-pan --warmup-ms 5000   # want "representative":true, "drawsWithoutTexture":0
```

Runs that went wrong look like zero-frame or over-1000-fps phases: display
sleep, a locked screen, a covered window or another Space. Hold the display
with `caffeinate -d -u`, and discard runs with `draws == 0` or fps over 130.
A ProMotion display drops to 60 Hz after the app stops presenting, so the
first frames after a rest are slow. Sample idle memory 12 s or more after
launch, once page surfaces have settled.

`representative` is false when a presented frame came through a CPU upload.
A failing IOSurface import shows as `drawsWithoutTexture` above 0.

### Fixture runs with memory

The spike's fixtures, three runs each, with memory samples folded into one
report per fixture:

```sh
mkdir -p runs
for fx in static-9 static-20 static-40 animated-20; do
  pages="${fx##*-}"
  : > "runs/rust-$fx.jsonl"
  for i in 1 2 3; do
    "$APP" --window 1600x1000 --bench all --warmup-ms 14000 "fixtures/$fx.canvas" \
      >> "runs/rust-$fx.jsonl" 2>> "runs/rust-$fx.log" &
    pid=$!
    sleep 12 && "$BENCH" rss --pid "$pid" > "runs/rust-$fx-mem-idle-$i.json"
    "$BENCH" rss --pid "$pid" --peak-ms 30000 > "runs/rust-$fx-mem-peak-$i.json" &
    wait "$pid"; wait
  done
  "$BENCH" assemble "runs/rust-$fx.jsonl" --fixture "$fx" --pages "$pages" \
    --memory-idle "runs/rust-$fx-mem-idle-1.json" --memory-peak "runs/rust-$fx-mem-peak-1.json" \
    > "runs/rust-$fx.json"
done
```

Take the idle memory sample at 12 seconds, not 6. At 6 the process tree still
holds about 500 MB it lets go of by 10.

The spike's Electron comparison (`electron-trace` and `compare`) is
deleted; `git log -- native/crates/specular-bench` has it. Its numbers are in
the run log under "Performance".

## Bundle

```sh
export CEF_PATH="$HOME/.local/share/cef"
crates/specular-shell/scripts/bundle-app.sh
open target/release/bundle/Specular.app
```

This builds `Specular.app`: the GPUI Kit shell with CEF, the CLI, the agent
helper, the starter space and an icon, signed ad hoc, so it runs on the Mac
that built it. It opens on a first-run view until you choose a space folder.
[`docs/native-app-bundle.md`](../docs/native-app-bundle.md) has the layout,
how a release is signed and published, and what is left.

`crates/specular-cef/scripts/bundle-macos.sh` is the plain development
bundle used above. It wraps a built binary in the layout CEF needs and adds
no icon, starter space or signature.

## Conventions

- Workspace lints in `Cargo.toml` are the contract: no `unwrap` or `expect`
  outside tests, `#[expect(lint, reason = "...")]` in place of `#[allow]`,
  docs on every public item, `// SAFETY:` on every `unsafe` block, and unsafe
  kept to the smallest module that needs it.
- `thiserror` in libraries, `anyhow` only in binaries.
- Every third-party dependency is declared once in
  `[workspace.dependencies]`. `gpui-kit` and `gpui-pre` are pinned with `=`,
  and a test fails if the lockfile has other versions.
- No wildcard arms over `Kind`, `Tool` or `Gesture`.
- Vocabulary follows [`CONTEXT.md`](../CONTEXT.md), which has a "Rust
  names" section mapping its terms to the Rust names.
- The deleted Electron app (`git show bc5253fa:src/...`) is a behavior
  reference, not a structure spec.
