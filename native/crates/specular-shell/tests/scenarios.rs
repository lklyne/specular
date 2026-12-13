//! Every headless scenario in `fixtures/scenarios/`, run as one test so
//! `cargo test --workspace` covers them. `SCENARIO=name` runs the ones whose
//! file name holds `name`, and fails when none does. What a run saves and
//! draws lands in `target/tmp/scenarios/<name>/`.
//!
//! With no GPU adapter nothing is run and the summary says so;
//! `SCENARIOS_REQUIRED=1` makes that a failure, for a job that must run them.

#![expect(clippy::unwrap_used, clippy::panic, reason = "a test fails loudly")]

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use specular_compositor::{CompositorError, GpuContext};

const RERUN: &str = "cargo test -p specular-shell --test scenarios -- --nocapture";

/// What a run found, chose and did, counted.
#[derive(Debug, Default, PartialEq, Eq)]
struct Summary {
    discovered: usize,
    selected: usize,
    attempted: usize,
    passed: usize,
    failed: usize,
    skipped: usize,
    /// Why the skipped scripts were not attempted.
    skip_reason: Option<String>,
    /// Steps the scripts that ran skipped, by step word. Every one is a
    /// step only a window can do.
    window_only_steps: BTreeMap<String, usize>,
}

impl fmt::Display for Summary {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "scenarios: {} discovered, {} selected, {} attempted, {} passed, {} failed, {} skipped",
            self.discovered, self.selected, self.attempted, self.passed, self.failed, self.skipped
        )?;
        if let Some(reason) = &self.skip_reason {
            write!(
                out,
                "\nSKIPPED: {} selected scripts not attempted, {reason}",
                self.skipped
            )?;
        }
        let steps: usize = self.window_only_steps.values().sum();
        write!(out, "\nskipped steps: {steps}")?;
        if steps > 0 {
            let words: Vec<String> = (self.window_only_steps.iter())
                .map(|(word, count)| format!("{word} {count}"))
                .collect();
            write!(out, " window-only ({})", words.join(", "))?;
        }
        Ok(())
    }
}

/// The scripts to run (`Ok`), the record of a run that attempts none
/// (`Err`), or why the run fails before any script: an explicit filter
/// that matches nothing, nothing to run at all, or no adapter in a run
/// that must happen. The adapter is asked for only once the selection
/// stands, so a bad filter fails on any machine.
type Plan<'a> = Result<Vec<&'a PathBuf>, Summary>;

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
    match adapter() {
        Ok(()) => Ok(Ok(selected)),
        Err(reason) if required => Err(format!(
            "SCENARIOS_REQUIRED is set and there is no GPU adapter ({reason}): \
             {} selected scripts not attempted",
            selected.len()
        )),
        Err(reason) => Ok(Err(Summary {
            discovered: discovered.len(),
            selected: selected.len(),
            skipped: selected.len(),
            skip_reason: Some(format!(
                "no GPU adapter ({reason}); SCENARIOS_REQUIRED=1 makes this a failure"
            )),
            ..Summary::default()
        })),
    }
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

/// The step word of a skipped step, which the report writes as
/// `line N: text`.
fn step_word(skipped: &str) -> String {
    let text = skipped.split_once(": ").map_or(skipped, |(_, text)| text);
    text.split_whitespace().next().unwrap_or("").to_owned()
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
        Ok(Ok(selected)) => selected,
        Ok(Err(unrun)) => {
            eprintln!("{unrun}");
            return;
        }
        Err(error) => panic!(
            "{error}\nthe names: ls fixtures/scenarios/*.txt; \
             SCENARIO=<part of a name> {RERUN}"
        ),
    };
    let names: Vec<String> = selected.iter().map(|path| name_of(path)).collect();
    eprintln!("selected {}: {}", names.len(), names.join(" "));

    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("scenarios");
    let queue = Mutex::new(selected);
    let summary = Mutex::new(Summary {
        discovered: discovered.len(),
        selected: names.len(),
        ..Summary::default()
    });
    let failed = Mutex::new(Vec::new());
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
                    summary.lock().unwrap().attempted += 1;
                    match specular_shell::run_scenario(script, &folder) {
                        Ok(report) => {
                            let mut summary = summary.lock().unwrap();
                            summary.passed += 1;
                            for step in &report.skipped {
                                let word = step_word(step);
                                *summary.window_only_steps.entry(word).or_default() += 1;
                            }
                            if report.skipped.is_empty() {
                                eprintln!("pass {name}");
                            } else {
                                eprintln!(
                                    "pass {name} (skipped {} window steps)",
                                    report.skipped.len()
                                );
                            }
                        }
                        Err(error) => {
                            // A run stops at its first failing step, which
                            // the error names as line N and the step.
                            eprintln!("FAIL {name}: {error:#}");
                            summary.lock().unwrap().failed += 1;
                            failed.lock().unwrap().push(name);
                        }
                    }
                }
            });
        }
    });
    let summary = summary.into_inner().unwrap();
    let mut failed = failed.into_inner().unwrap();
    failed.sort();
    eprintln!("{summary}");
    for name in &failed {
        eprintln!(
            "rerun: SCENARIO={name} {RERUN}  (output in {})",
            out.join(name).display()
        );
    }
    assert!(failed.is_empty(), "scenarios failed: {}", failed.join(" "));
    assert_eq!(
        summary.attempted, summary.selected,
        "not every selected scenario ran"
    );
}

fn shown(planned: Result<Plan<'_>, String>) -> String {
    match planned {
        Ok(Ok(selected)) => {
            let names: Vec<String> = selected.iter().map(|path| name_of(path)).collect();
            format!("run {}", names.join(" "))
        }
        Ok(Err(unrun)) => unrun.to_string(),
        Err(error) => format!("error: {error}"),
    }
}

/// The run's shape before any script runs: selection resolves before the
/// adapter is asked for, and a missing adapter is recorded or fails.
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
    let rows = [
        (
            plan(&discovered, None, gpu, false),
            "run sidebar sidebar-rows tabs",
        ),
        (
            plan(&discovered, Some("side"), gpu, true),
            "run sidebar sidebar-rows",
        ),
        (plan(&discovered, Some("__none__"), never, true), unmatched),
        (plan(&discovered, Some("__none__"), never, false), unmatched),
        (
            plan(&[], None, never, false),
            "error: no scenarios found in fixtures/scenarios/",
        ),
        (
            plan(&discovered, Some("side"), no_gpu, true),
            "error: SCENARIOS_REQUIRED is set and there is no GPU adapter (none found): \
             2 selected scripts not attempted",
        ),
        (
            plan(&discovered, Some("side"), no_gpu, false),
            "scenarios: 3 discovered, 2 selected, 0 attempted, 0 passed, 0 failed, 2 skipped\n\
             SKIPPED: 2 selected scripts not attempted, no GPU adapter (none found); \
             SCENARIOS_REQUIRED=1 makes this a failure\n\
             skipped steps: 0",
        ),
    ];
    for (planned, want) in rows {
        assert_eq!(shown(planned), want);
    }
}
