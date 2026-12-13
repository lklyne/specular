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
