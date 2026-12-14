//! What a run found, chose and did, counted, and the summary it prints.

use std::collections::BTreeMap;
use std::fmt;

/// What a run found, chose and did, counted.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Summary {
    pub(crate) discovered: usize,
    pub(crate) selected: usize,
    pub(crate) attempted: usize,
    pub(crate) passed: usize,
    pub(crate) failed: usize,
    /// Scripts that passed without running a step.
    pub(crate) ran_nothing: usize,
    pub(crate) skipped: usize,
    /// Why the skipped scripts were not attempted.
    pub(crate) skip_reason: Option<String>,
    /// Steps the attempted scripts skipped, by step word, the failed ones'
    /// included. Every one is a step only a window can do.
    pub(crate) window_only_steps: BTreeMap<String, usize>,
}

impl fmt::Display for Summary {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "scenarios: {} discovered, {} selected, {} attempted, {} passed, {} failed, \
             {} ran nothing, {} skipped",
            self.discovered,
            self.selected,
            self.attempted,
            self.passed,
            self.failed,
            self.ran_nothing,
            self.skipped
        )?;
        if let Some(reason) = &self.skip_reason {
            write!(
                out,
                "\nunavailable: headless scenarios: {} selected scripts not attempted, {reason}",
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

/// How one attempted script ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    Passed,
    Failed,
    /// It passed without running a step, so it checked nothing.
    RanNothing,
}

/// One attempted script: how it ended and the steps it skipped, as the
/// runner's report writes them (`line N: text`).
pub(crate) struct Ran {
    pub(crate) outcome: Outcome,
    pub(crate) skipped: Vec<String>,
}

impl Ran {
    pub(crate) fn of(
        result: &Result<specular_shell::Report, specular_shell::ScenarioFailed>,
    ) -> Self {
        match result {
            Ok(report) => Self {
                outcome: if report.executed == 0 {
                    Outcome::RanNothing
                } else {
                    Outcome::Passed
                },
                skipped: report.skipped.clone(),
            },
            Err(failed) => Self {
                outcome: Outcome::Failed,
                skipped: failed.report.skipped.clone(),
            },
        }
    }
}

/// Counts the attempted scripts' outcomes and their skipped steps.
pub(crate) fn tally(discovered: usize, selected: usize, ran: &[Ran]) -> Summary {
    let mut summary = Summary {
        discovered,
        selected,
        attempted: ran.len(),
        ..Summary::default()
    };
    for script in ran {
        match script.outcome {
            Outcome::Passed => summary.passed += 1,
            Outcome::Failed => summary.failed += 1,
            Outcome::RanNothing => summary.ran_nothing += 1,
        }
        for step in &script.skipped {
            *summary
                .window_only_steps
                .entry(step_word(step))
                .or_default() += 1;
        }
    }
    summary
}

/// The step word of a skipped step, which the report writes as
/// `line N: text`.
pub(crate) fn step_word(skipped: &str) -> String {
    let text = skipped.split_once(": ").map_or(skipped, |(_, text)| text);
    text.split_whitespace().next().unwrap_or("").to_owned()
}
