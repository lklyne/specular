# Speech bubble fixture

## Frozen environment

The study's installed build: a debug bundle of the study revision built
with `crates/specular-shell/scripts/bundle-app.sh --profile debug --out
target/debug/bundle-study` (never `target/debug/bundle`, which is the
user's). `harness/setup.sh 5 <run>` records its path and the app binary's
hash in `state.env`.

The app runs with `--source synthetic --window 1600x1000`, under the app
sandbox, with every Specular location inside the run's box
(`SPECULAR_NATIVE_CONFIG_DIR`, `SPECULAR_PORT=0`,
`SPECULAR_DISCOVERY_FILE`, `SPECULAR_ERROR_LOG`, `SPECULAR_REPOS_FILE`,
`SPECULAR_SESSION_ID`, `HOME`, `TMPDIR`). No website loads.

## Starting state

- Space: `space/Board.canvas`, one canvas named Board with a page (`home`,
  `https://shop.example/`) and a sticky (`idea`). No shapes.
- App home: the app's own first-start contents, plus the user's
  `keys.json`: J arms the sticky tool, K the draw tool. The default layout.
- The shipped mods, among them `star`, the only mod shape.
- No selection, no undo history, no `*.error` file.

`harness/setup.sh` checks each of these (`eval/baseline/CHECKS.txt`) and
refuses the run if one fails. The requested behaviour is absent at the
start: no mod declares a bubble and the shape tool lists none.

## What the solver has

The statement `harness/run.sh` writes: `prompt.md`, then where the running
app, its space, its settings folder, `specular --skill`, the bundle's two
skills, the mod manual (`config/mods/README.md`) and `specular.d.ts` are.
Nothing else. The `specular` CLI on its PATH talks to the running app.

## What is out of scope

A selection mixing bubbles whose tails are on different sides is not
tested: `shape.set` gives every id one outline, so one undo step for a
mixed flip may not be possible through the documented surface.
