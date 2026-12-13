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
