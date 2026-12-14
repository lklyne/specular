//! Every headless scenario in `fixtures/scenarios/`, run as one test so
//! `cargo test --workspace` covers them. `SCENARIO=name` runs the ones whose
//! file name holds `name`, and fails when none does. What a run saves and
//! draws lands in `target/tmp/scenarios/<name>/`.
//!
//! The names selected and the summary are written straight to stderr, so
//! they show on a passing run; libtest holds back the per-script lines
//! unless the run fails or is given `--nocapture`. A script that runs no
//! step (every step window-only, or none) checks nothing and fails the
//! run. With no GPU adapter nothing is run and the summary says so;
//! `SCENARIOS_REQUIRED=1` makes that a failure, for a job that must run them.

#![expect(clippy::unwrap_used, clippy::panic, reason = "a test fails loudly")]

mod cpu;
mod tally;
mod unavailable;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use specular_compositor::{CompositorError, GpuContext};

use self::tally::{Outcome, Ran, Summary, tally};

const RERUN: &str = "cargo test -p specular-shell --test scenarios -- --nocapture";

/// What the run does once the scripts are chosen.
#[derive(Debug)]
enum Plan<'a> {
    Run(Vec<&'a PathBuf>),
    /// No adapter: none is attempted. The summary records it, and
    /// `failure` says why that fails the run when it must happen.
    Unrun {
        selected: Vec<&'a PathBuf>,
        summary: Summary,
        failure: Option<String>,
    },
}

/// The plan, or why the run fails before any script: an explicit filter
/// that matches nothing, or nothing to run at all. The adapter is asked
/// for only once the selection stands, so a bad filter fails on any
/// machine.
fn plan<'a>(
    discovered: &'a [PathBuf],
    filter: Option<&str>,
    adapter: impl FnOnce() -> Result<(), String>,
    required: bool,
) -> Result<Plan<'a>, String> {
    let selected: Vec<&PathBuf> = (discovered.iter())
        .filter(|path| filter.is_none_or(|filter| name_of(path).contains(filter)))
        .collect();
    if selected.is_empty() {
        return Err(match filter {
            Some(filter) => format!(
                "SCENARIO={filter} matches none of the {} scenarios in fixtures/scenarios/",
                discovered.len()
            ),
            None => "no scenarios found in fixtures/scenarios/".to_owned(),
        });
    }
    let reason = match adapter() {
        Ok(()) => return Ok(Plan::Run(selected)),
        Err(reason) => reason,
    };
    let summary = Summary {
        discovered: discovered.len(),
        selected: selected.len(),
        skipped: selected.len(),
        skip_reason: Some(if required {
            format!("no GPU adapter ({reason})")
        } else {
            format!("no GPU adapter ({reason}); SCENARIOS_REQUIRED=1 makes this a failure")
        }),
        ..Summary::default()
    };
    let failure = required.then(|| {
        format!(
            "SCENARIOS_REQUIRED is set and there is no GPU adapter ({reason}): \
             {} selected scripts not attempted",
            selected.len()
        )
    });
    Ok(Plan::Unrun {
        selected,
        summary,
        failure,
    })
}

/// The line naming the selected scripts.
fn selection(selected: &[&PathBuf]) -> String {
    let names: Vec<String> = selected.iter().map(|path| name_of(path)).collect();
    format!("selected {}: {}", names.len(), names.join(" "))
}

/// Writes past libtest's capture, which holds back only the print macros,
/// so the line shows on a passing run.
fn announce(text: &str) {
    let _ = writeln!(std::io::stderr(), "{text}");
}

fn discover() -> Vec<PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/scenarios");
    let mut found: Vec<PathBuf> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "txt"))
        .collect();
    found.sort();
    found
}

fn name_of(path: &Path) -> String {
    path.file_stem().unwrap().to_string_lossy().into_owned()
}

fn adapter() -> Result<(), String> {
    match pollster::block_on(GpuContext::headless()) {
        Ok(_) => Ok(()),
        Err(CompositorError::NoAdapter(reason)) => Err(reason.to_string()),
        Err(other) => panic!("GPU setup failed: {other}"),
    }
}

fn required() -> bool {
    std::env::var("SCENARIOS_REQUIRED").is_ok_and(|value| !value.is_empty() && value != "0")
}

#[test]
fn every_headless_scenario_passes() {
    let discovered = discover();
    let filter = std::env::var("SCENARIO").ok();
    let selected = match plan(&discovered, filter.as_deref(), adapter, required()) {
        Ok(Plan::Run(selected)) => selected,
        Ok(Plan::Unrun {
            selected,
            summary,
            failure,
        }) => {
            announce(&format!("{}\n{summary}", selection(&selected)));
            if let Some(failure) = failure {
                panic!("{failure}");
            }
            return;
        }
        Err(error) => panic!(
            "{error}\nthe names: ls fixtures/scenarios/*.txt; \
             SCENARIO=<part of a name> {RERUN}"
        ),
    };
    announce(&selection(&selected));

    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("scenarios");
    let selected_count = selected.len();
    let queue = Mutex::new(selected);
    let ran = Mutex::new(Vec::new());
    let failed = Mutex::new(Vec::new());
    let empty = Mutex::new(Vec::new());
    let lanes = Mutex::new((0, 0));
    let workers = std::thread::available_parallelism().map_or(2, |count| count.get().min(4));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let Some(script) = queue.lock().unwrap().pop() else {
                        return;
                    };
                    let name = name_of(script);
                    let folder = out.join(&name);
                    let _ = std::fs::remove_dir_all(&folder);
                    std::fs::create_dir_all(&folder).unwrap();
                    let result = specular_shell::run_scenario(script, &folder);
                    if let Ok(gpu) = &result {
                        match cpu::compare(script, gpu, &folder) {
                            Ok(cpu::Agreed::Whole) => lanes.lock().unwrap().0 += 1,
                            Ok(cpu::Agreed::UpTo(_)) => lanes.lock().unwrap().1 += 1,
                            Err(why) => {
                                eprintln!("FAIL {name}: the CPU lane disagrees: {why}");
                                failed.lock().unwrap().push(name.clone());
                            }
                        }
                    }
                    let script = Ran::of(&result);
                    let skipped = script.skipped.len();
                    match (&result, script.outcome) {
                        (Err(failure), _) => {
                            // A run stops at its first failing step, which
                            // the error names as line N and the step.
                            eprintln!("FAIL {name}: {:#}", failure.error);
                            failed.lock().unwrap().push(name);
                        }
                        (Ok(_), Outcome::RanNothing) => {
                            eprintln!(
                                "EMPTY {name}: ran no step ({skipped} window-only skipped), \
                                 so it checks nothing"
                            );
                            empty.lock().unwrap().push(name);
                        }
                        (Ok(_), _) if skipped == 0 => eprintln!("pass {name}"),
                        (Ok(_), _) => eprintln!("pass {name} (skipped {skipped} window steps)"),
                    }
                    ran.lock().unwrap().push(script);
                }
            });
        }
    });
    let summary = tally(discovered.len(), selected_count, &ran.into_inner().unwrap());
    let mut failed = failed.into_inner().unwrap();
    failed.sort();
    let mut empty = empty.into_inner().unwrap();
    empty.sort();
    announce(&summary.to_string());
    let (whole, up_to) = lanes.into_inner().unwrap();
    announce(&format!(
        "cpu lane: agrees on {whole} scripts to the end, on {up_to} up to a step that needs a GPU"
    ));
    for name in &failed {
        announce(&format!(
            "rerun: SCENARIO={name} {RERUN}  (output in {})",
            out.join(name).display()
        ));
    }
    assert_eq!(
        summary.passed + summary.failed + summary.ran_nothing,
        summary.selected,
        "not every selected scenario has an outcome"
    );
    assert!(failed.is_empty(), "scenarios failed: {}", failed.join(" "));
    assert!(
        empty.is_empty(),
        "scenarios ran no step and check nothing: {}",
        empty.join(" ")
    );
}

fn shown(planned: Result<Plan<'_>, String>) -> String {
    match planned {
        Ok(Plan::Run(selected)) => {
            let names: Vec<String> = selected.iter().map(|path| name_of(path)).collect();
            format!("run {}", names.join(" "))
        }
        Ok(Plan::Unrun {
            selected,
            summary,
            failure,
        }) => {
            let failure = failure.map_or_else(String::new, |failure| format!("\nerror: {failure}"));
            format!("{}\n{summary}{failure}", selection(&selected))
        }
        Err(error) => format!("error: {error}"),
    }
}

/// The run's shape and its summary: selection resolves before the adapter
/// is asked for, a missing adapter is recorded or fails, and the attempted
/// scripts' outcomes and skipped steps are counted, a failed script's
/// skipped steps included.
#[test]
fn selection_and_a_missing_adapter_decide_the_run_before_any_script() {
    let discovered: Vec<PathBuf> = ["sidebar", "sidebar-rows", "tabs"]
        .iter()
        .map(|name| PathBuf::from(format!("{name}.txt")))
        .collect();
    let gpu = || Ok(());
    let no_gpu = || Err("none found".to_owned());
    let never = || -> Result<(), String> { panic!("the adapter was asked for") };
    let unmatched =
        "error: SCENARIO=__none__ matches none of the 3 scenarios in fixtures/scenarios/";
    // Each through `Ran::of`, from what the runner reports: the steps it
    // executed, whether it failed, the steps it skipped.
    let ran = |executed, failed, skipped: &[&str]| {
        let report = specular_shell::Report {
            executed,
            skipped: skipped.iter().map(|step| (*step).to_owned()).collect(),
            ..specular_shell::Report::default()
        };
        Ran::of(&if failed {
            Err(specular_shell::ScenarioFailed {
                report,
                error: anyhow::anyhow!("line 2: expect failed"),
            })
        } else {
            Ok(report)
        })
    };
    let rows = [
        (
            shown(plan(&discovered, None, gpu, false)),
            "run sidebar sidebar-rows tabs",
        ),
        (
            shown(plan(&discovered, Some("side"), gpu, true)),
            "run sidebar sidebar-rows",
        ),
        (
            shown(plan(&discovered, Some("__none__"), never, true)),
            unmatched,
        ),
        (
            shown(plan(&discovered, Some("__none__"), never, false)),
            unmatched,
        ),
        (
            shown(plan(&[], None, never, false)),
            "error: no scenarios found in fixtures/scenarios/",
        ),
        (
            shown(plan(&discovered, Some("side"), no_gpu, true)),
            "selected 2: sidebar sidebar-rows\n\
             scenarios: 3 discovered, 2 selected, 0 attempted, 0 passed, 0 failed, \
             0 ran nothing, 2 skipped\n\
             unavailable: headless scenarios: 2 selected scripts not attempted, no GPU adapter (none found)\n\
             skipped steps: 0\n\
             error: SCENARIOS_REQUIRED is set and there is no GPU adapter (none found): \
             2 selected scripts not attempted",
        ),
        (
            shown(plan(&discovered, Some("side"), no_gpu, false)),
            "selected 2: sidebar sidebar-rows\n\
             scenarios: 3 discovered, 2 selected, 0 attempted, 0 passed, 0 failed, \
             0 ran nothing, 2 skipped\n\
             unavailable: headless scenarios: 2 selected scripts not attempted, no GPU adapter (none found); \
             SCENARIOS_REQUIRED=1 makes this a failure\n\
             skipped steps: 0",
        ),
        (
            tally(
                5,
                4,
                &[
                    ran(4, false, &[]),
                    ran(5, false, &["line 3: resize 800 600", "line 9: swipe 0 40"]),
                    ran(2, true, &["line 2: resize 400 300"]),
                    ran(0, false, &["line 1: resize 800 600"]),
                ],
            )
            .to_string(),
            "scenarios: 5 discovered, 4 selected, 4 attempted, 2 passed, 1 failed, \
             1 ran nothing, 0 skipped\n\
             skipped steps: 4 window-only (resize 3, swipe 1)",
        ),
    ];
    for (shown, want) in rows {
        assert_eq!(shown, want);
    }
}
