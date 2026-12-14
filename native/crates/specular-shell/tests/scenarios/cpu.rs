//! The CPU lane: the same scripts through the same parser, driver,
//! synthetic pages and `update`, with no GPU adapter
//! (`specular_shell::run_scenario_cpu`). It runs on any machine:
//!
//! ```sh
//! cargo test -p specular-shell --test scenarios cpu_lane -- --nocapture
//! ```
//!
//! A script that comes to what only the GPU produces (a Document's rows, an
//! image) is unavailable on this lane, listed with the reason, never
//! counted as passed. Where an adapter exists, `every_headless_scenario_passes`
//! runs each script on both lanes and [`compare`]s them.

use std::path::Path;
use std::sync::Mutex;

use specular_shell::{Report, ScenarioFailed, run_scenario_cpu};

use super::{Plan, announce, discover, name_of, plan, selection};

/// Set to `1` on the sandboxed child run, which writes in a folder of its
/// own so it does not clear the parent's. It is a marker, not a path: the
/// lane deletes what it writes in, so the folders are named here only.
const NO_ADAPTER_RUN: &str = "CPU_LANE_NO_ADAPTER";

const RERUN: &str = "cargo test -p specular-shell --test scenarios cpu_lane -- --nocapture";

/// Scripts that must run to their end on the CPU lane, one for each thing
/// the lane is for: selection, mutation and undo, a page's behavior, and
/// saving then reopening. Should one start to need a GPU, the lane has
/// lost what it exists to check, and the test fails.
const MUST_PASS: [&str; 4] = ["select", "item-add", "page-history", "comment-tool"];

/// How far the CPU lane agreed with the GPU lane on one script.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Agreed {
    /// Every step's state and every file saved are the same.
    Whole,
    /// The same up to the step the CPU lane could not go past.
    UpTo(String),
}

/// Runs `script` on the CPU lane into `folder/cpu` and compares it with
/// the GPU lane's `gpu` report and the files it wrote into `folder`: the
/// state after each step and the bytes of each file both wrote.
pub(crate) fn compare(script: &Path, gpu: &Report, folder: &Path) -> Result<Agreed, String> {
    let out = folder.join("cpu");
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).map_err(|error| error.to_string())?;
    let (states, agreed) = match run_scenario_cpu(script, &out) {
        Ok(cpu) => {
            if cpu.states.len() != gpu.states.len() {
                return Err(format!(
                    "the CPU lane ran {} steps, the GPU lane {}",
                    cpu.states.len(),
                    gpu.states.len()
                ));
            }
            (cpu.states, Agreed::Whole)
        }
        Err(failed) => match failed.needs_gpu() {
            Some(reason) => {
                let reason = reason.to_string();
                (failed.report.states, Agreed::UpTo(reason))
            }
            None => return Err(format!("fails on the CPU lane only: {:#}", failed.error)),
        },
    };
    if let Some(((line, _), _)) = (states.iter().zip(&gpu.states)).find(|(cpu, gpu)| cpu != gpu) {
        return Err(format!(
            "line {line}: the state differs from the GPU lane's"
        ));
    }
    same_files(&out, folder)?;
    Ok(agreed)
}

/// Fails on the first file the CPU lane wrote that the GPU lane wrote
/// otherwise.
fn same_files(cpu: &Path, gpu: &Path) -> Result<(), String> {
    let entries = std::fs::read_dir(cpu).map_err(|error| error.to_string())?;
    for entry in entries {
        let path = entry.map_err(|error| error.to_string())?.path();
        if !path.is_file() {
            continue;
        }
        let name = path.file_name().unwrap_or_default();
        let theirs = std::fs::read(gpu.join(name)).unwrap_or_default();
        if std::fs::read(&path).unwrap_or_default() != theirs {
            return Err(format!("{} differs from the GPU lane's", name.display()));
        }
    }
    Ok(())
}

/// How one script ended on the CPU lane.
enum Ended {
    Passed(Report),
    Failed(String),
    RanNothing,
    Unavailable(String),
}

fn ended(result: Result<Report, ScenarioFailed>) -> Ended {
    match result {
        Ok(report) if report.executed == 0 => Ended::RanNothing,
        Ok(report) => Ended::Passed(report),
        Err(failed) => match failed.needs_gpu() {
            Some(reason) => Ended::Unavailable(reason.to_string()),
            None => Ended::Failed(format!("{:#}", failed.error)),
        },
    }
}

/// Every selected script on the CPU lane. Fails when one fails, runs no
/// step, or is one of [`MUST_PASS`] and did not run to its end; the
/// unavailable ones are listed with the reason.
#[test]
fn every_scenario_on_the_cpu_lane() {
    let discovered = discover();
    let filter = std::env::var("SCENARIO").ok();
    let selected = match plan(&discovered, filter.as_deref(), || Ok(()), true) {
        Ok(Plan::Run(selected)) => selected,
        Ok(Plan::Unrun { .. }) => unreachable!("the CPU lane needs no adapter"),
        Err(error) => panic!("{error}\nSCENARIO=<part of a name> {RERUN}"),
    };
    announce(&format!("cpu lane: {}", selection(&selected)));
    let folder = if std::env::var(NO_ADAPTER_RUN).is_ok_and(|marker| marker == "1") {
        "scenarios-cpu-no-adapter"
    } else {
        "scenarios-cpu"
    };
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(folder);
    let queue = Mutex::new(selected.clone());
    let ended_all = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(2, |count| count.get().min(4));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(script) = queue.lock().unwrap().pop() {
                    let name = name_of(script);
                    let folder = out.join(&name);
                    let _ = std::fs::remove_dir_all(&folder);
                    std::fs::create_dir_all(&folder).unwrap();
                    let end = ended(run_scenario_cpu(script, &folder));
                    ended_all.lock().unwrap().push((name, end));
                }
            });
        }
    });
    let mut ended_all = ended_all.into_inner().unwrap();
    ended_all.sort_by(|a, b| a.0.cmp(&b.0));
    let (mut passed, mut failed, mut empty, mut unavailable, mut undrawn) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), 0);
    for (name, end) in &ended_all {
        match end {
            Ended::Passed(report) => {
                undrawn += report.undrawn.len();
                passed.push(name.as_str());
                eprintln!("pass {name}");
            }
            Ended::Failed(error) => {
                eprintln!("FAIL {name}: {error}");
                failed.push(name.as_str());
            }
            Ended::RanNothing => {
                eprintln!("EMPTY {name}: ran no step, so it checks nothing");
                empty.push(name.as_str());
            }
            Ended::Unavailable(reason) => {
                unavailable.push(format!("unavailable: cpu lane: {name}: {reason}"));
            }
        }
    }
    announce(&format!(
        "cpu lane: {} discovered, {} selected, {} passed, {} failed, {} ran nothing, \
         {} unavailable (need a GPU)\nundrawn steps: {undrawn} snapshot, run without their pixels",
        discovered.len(),
        selected.len(),
        passed.len(),
        failed.len(),
        empty.len(),
        unavailable.len(),
    ));
    announce(&unavailable.join("\n"));
    for name in &failed {
        announce(&format!("rerun: SCENARIO={name} {RERUN}"));
    }
    assert!(
        failed.is_empty(),
        "failed on the CPU lane: {}",
        failed.join(" ")
    );
    assert!(empty.is_empty(), "ran no step: {}", empty.join(" "));
    let lost: Vec<&str> = (MUST_PASS.iter().copied())
        .filter(|must| selected.iter().any(|path| name_of(path) == *must))
        .filter(|must| !passed.contains(must))
        .collect();
    assert!(
        lost.is_empty(),
        "must run to the end on the CPU lane: {}",
        lost.join(" ")
    );
}

/// The lane can fail: a wrong `expect` fails it, naming the line, where the
/// right one passes, and a Document makes the script unavailable, not
/// passed.
#[test]
fn a_wrong_expect_fails_the_cpu_lane() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cpu-lane-can-fail");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let scripts = [
        (
            "right",
            "tool sticky\nclick 400 300\nexpect count sticky 1\n",
        ),
        (
            "wrong",
            "tool sticky\nclick 400 300\nexpect count sticky 7\n",
        ),
        (
            "document",
            "tool document\nclick 400 300\nexpect count entities 1\n",
        ),
    ];
    let shown: Vec<String> = (scripts.iter())
        .map(|(name, text)| {
            let script = folder.join(format!("{name}.txt"));
            std::fs::write(&script, text).unwrap();
            let out = folder.join(name);
            std::fs::create_dir_all(&out).unwrap();
            match ended(run_scenario_cpu(&script, &out)) {
                Ended::Passed(report) => format!("{name}: pass, {} steps", report.executed),
                Ended::Failed(error) => format!("{name}: FAIL {error}"),
                Ended::RanNothing => format!("{name}: ran nothing"),
                Ended::Unavailable(reason) => format!("{name}: unavailable: {reason}"),
            }
        })
        .collect();
    assert_eq!(
        shown,
        [
            "right: pass, 3 steps",
            "wrong: FAIL line 3: `expect count sticky 7`: sticky entities is 1, expected 7",
            "document: unavailable: needs a GPU adapter, which the CPU lane does not create: \
             a Document's rows are measured by the GPU text pass",
        ]
    );
}

/// A sandbox in which macOS gives a process no GPU: Metal finds no
/// adapter once IO Kit cannot be opened.
#[cfg(target_os = "macos")]
const NO_GPU: &str = "(version 1)(allow default)(deny iokit-open)";

/// Runs this test binary's test `name` in the [`NO_GPU`] sandbox, with
/// `env` set: whether it passed, and what it wrote.
#[cfg(target_os = "macos")]
fn in_no_gpu_sandbox(name: &str, env: &[(&str, &str)]) -> (bool, String) {
    let ran = std::process::Command::new("/usr/bin/sandbox-exec")
        .args(["-p", NO_GPU])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .envs(env.iter().copied())
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&ran.stdout).into_owned() + &String::from_utf8_lossy(&ran.stderr);
    (ran.status.success(), text)
}

/// The CPU lane passes in a process that cannot have an adapter. First the
/// GPU lane is shown to find none there, so the sandbox is known to take
/// the GPU away; then the whole CPU lane runs in it.
#[cfg(target_os = "macos")]
#[test]
fn the_cpu_lane_passes_with_no_adapter_to_be_had() {
    let (passed, text) = in_no_gpu_sandbox(
        "every_headless_scenario_passes",
        &[("SCENARIO", "select"), ("SCENARIOS_REQUIRED", "1")],
    );
    assert!(
        !passed && text.contains("there is no GPU adapter"),
        "the sandbox left the GPU lane an adapter:\n{text}"
    );
    let (passed, text) = in_no_gpu_sandbox(
        "cpu::every_scenario_on_the_cpu_lane",
        &[(NO_ADAPTER_RUN, "1")],
    );
    let summary: Vec<&str> = (text.lines())
        .filter(|line| line.starts_with("cpu lane: ") && !line.contains("selected "))
        .collect();
    announce(&format!("with no adapter, {}", summary.join("\n")));
    assert!(passed, "the CPU lane failed with no adapter:\n{text}");
}
