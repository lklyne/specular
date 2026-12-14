//! A script's `wait`, kept to the wall clock.
//!
//! GPUI's timers on macOS are armed on `DISPATCH_TIME_NOW`, whose clock
//! stops while the Mac sleeps, so one long timer outlasts the time asked by
//! every minute of sleep inside it. The wait re-arms in short spans against
//! the wall clock instead, and ends at most one span after its deadline
//! once the Mac is awake.

use std::time::{Duration, SystemTime};

use gpui_kit::AsyncApp;

/// The longest one timer of a wait is armed for.
const SPAN: Duration = Duration::from_secs(1);

/// Waits `ms` milliseconds of wall-clock time.
pub(super) async fn wait(ms: u64, cx: &AsyncApp) {
    let deadline = SystemTime::now() + Duration::from_millis(ms);
    while let Some(span) = next_span(deadline, SystemTime::now()) {
        cx.background_executor().timer(span).await;
    }
}

/// How long to arm the next timer for at `now`, or `None` once `deadline`
/// has passed. A clock set back lengthens the wait by as much; it never
/// ends it early.
fn next_span(deadline: SystemTime, now: SystemTime) -> Option<Duration> {
    let left = deadline.duration_since(now).ok()?;
    (!left.is_zero()).then(|| left.min(SPAN))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wait_re_arms_against_the_wall_clock_until_its_deadline() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
        let deadline = start + Duration::from_mins(65);
        let ms = Duration::from_millis;
        let cases = [
            // a long wait is armed one span at a time
            (start, Some(SPAN)),
            // the last span is what is left
            (deadline - ms(250), Some(ms(250))),
            // a sleep that ran past the deadline ends the wait at once
            (deadline + Duration::from_mins(19), None),
            (deadline, None),
            // a sleep short of it leaves only the rest
            (
                start + Duration::from_mins(64) + Duration::from_secs(59) + ms(600),
                Some(ms(400)),
            ),
        ];
        for (now, span) in cases {
            assert_eq!(next_span(deadline, now), span, "at {now:?}");
        }
    }
}
