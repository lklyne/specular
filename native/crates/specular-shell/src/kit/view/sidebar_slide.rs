//! The sidebar sliding open and shut.
//!
//! The app shows or hides the sidebar at once, and its panels are read
//! from it a few times a second at most. The slide is the window's own:
//! each frame GPUI draws while one runs, the layout is solved again with
//! the sidebar's block at a share of its width
//! ([`specular_interact::Shown::sidebar_slide`]), so the card's edge moves
//! at the display's rate with no model built again.

use std::time::{Duration, Instant};

/// How long a slide takes.
const SLIDE: Duration = Duration::from_millis(260);

/// A slide in flight.
#[derive(Debug, Clone, Copy)]
struct Run {
    from: f32,
    to: f32,
    started: Instant,
}

impl Run {
    /// How open the sidebar is at `now`, or `None` once it has arrived.
    fn open_at(self, now: Instant) -> Option<f32> {
        let share = now.duration_since(self.started).as_secs_f32() / SLIDE.as_secs_f32();
        (share < 1.0).then(|| {
            let eased = gpui_kit::ease_out_quint()(share);
            self.from + (self.to - self.from) * eased
        })
    }
}

/// What the window remembers of the sidebar between frames.
#[derive(Debug, Default)]
pub(super) struct SidebarSlide {
    /// Whether the sidebar was shown at the last frame.
    shown: Option<bool>,
    run: Option<Run>,
}

impl SidebarSlide {
    /// The share of its width the sidebar's block takes at `now`, with the
    /// app showing it or not (`shown`), or `None` at rest. A change of
    /// `shown` starts a slide from where the block is, unless `still`.
    pub(super) fn step(&mut self, shown: bool, still: bool, now: Instant) -> Option<f32> {
        let rest = |shown| if shown { 1.0 } else { 0.0 };
        if let Some(before) = self.shown.filter(|before| *before != shown) {
            let from = (self.run)
                .and_then(|run| run.open_at(now))
                .unwrap_or_else(|| rest(before));
            self.run = Some(Run {
                from,
                to: rest(shown),
                started: now,
            });
        }
        self.shown = Some(shown);
        if still {
            self.run = None;
        }
        let open = self.run?.open_at(now);
        if open.is_none() {
            self.run = None;
        }
        open
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_toggle_slides_from_where_the_block_is_and_comes_to_rest() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut slide = SidebarSlide::default();
        assert_eq!(slide.step(false, false, at(0)), None, "the first frame");
        assert_eq!(slide.step(true, false, at(10)), Some(0.0));
        let part = slide.step(true, false, at(60)).expect("still sliding");
        assert!(part > 0.0 && part < 1.0);
        // Shut again part way: it goes back from there.
        assert_eq!(slide.step(false, false, at(60)), Some(part));
        assert_eq!(slide.step(false, false, at(1_000)), None);
        assert_eq!(slide.step(true, true, at(1_010)), None, "held still");
    }
}
