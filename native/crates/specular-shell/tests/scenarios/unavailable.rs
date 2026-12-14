//! `fixtures/scenarios/run.sh` on a suite this machine cannot run: it says
//! `unavailable: <suite>: <reason>` and exits 3, never 0, and runs nothing.

use std::path::Path;
use std::process::Command;

/// Runs `run.sh` with `args` and `env`, through `wrap` when given: its
/// exit code and what it printed.
fn run_sh(wrap: &[&str], args: &[&str], env: &[(&str, &str)]) -> (Option<i32>, String) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/scenarios/run.sh");
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("run-sh-unavailable");
    let mut command = match wrap.split_first() {
        Some((program, wrap_args)) => {
            let mut command = Command::new(program);
            command.args(wrap_args).arg(&script);
            command
        }
        None => Command::new(&script),
    };
    let ran = (command.args(args))
        .env("SCENARIO_OUT", &out)
        .envs(env.iter().copied())
        .output()
        .unwrap();
    (
        ran.status.code(),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
    )
}

#[test]
fn a_suite_that_cannot_run_here_is_unavailable_not_passed() {
    let missing = "/nonexistent/specular";
    let mut rows = Vec::new();
    rows.push((
        run_sh(&[], &["--cef"], &[("CEF_APP", missing)]),
        format!(
            "unavailable: cef: no CEF build at {missing}; build with --features cef and \
             bundle it (native/README.md)\n0 passed, unavailable: cef\n"
        ),
    ));
    // No window server to reach stands for a machine with no login
    // session on the display. `false` stands in for the app, so a check
    // that let the run through would fail it, not open a window.
    #[cfg(target_os = "macos")]
    rows.push((
        run_sh(
            &[
                "/usr/bin/sandbox-exec",
                "-p",
                "(version 1)(allow default)\
                 (deny mach-lookup (global-name \"com.apple.windowserver.active\"))",
            ],
            &["--kit"],
            &[("KIT_APP", "/usr/bin/false")],
        ),
        "unavailable: kit: no login session on the display\n0 passed, unavailable: kit\n"
            .to_owned(),
    ));
    for ((code, printed), want) in rows {
        assert_eq!((code, printed), (Some(3), want));
    }
}
