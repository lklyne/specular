//! The hover card: one overlay of kind `hover` that opens when the pointer
//! has rested on its anchor a moment and closes a moment after the pointer
//! has left both the anchor and the card. The mod that draws the anchor
//! says when the pointer comes and goes (`overlay.hover`,
//! `overlay.unhover`), the window says the same of the card, and the clock
//! does the rest here.

use super::{OverlayKind, OverlaySpec};
use crate::App;

/// How long the pointer rests on an anchor before its card opens.
const OPEN_DELAY_MS: u64 = 350;

/// How long the card stays after the pointer has left it and its anchor:
/// time to cross the gap between them.
const CLOSE_DELAY_MS: u64 = 200;

/// Where the pointer is, as far as the hover card goes.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Hover {
    /// The card asked for by the anchor under the pointer, and when it
    /// opens.
    waiting: Option<(OverlaySpec, u64)>,
    on_anchor: bool,
    on_card: bool,
    /// When the pointer left both.
    left_at: Option<u64>,
}

fn shown(app: &App) -> Option<usize> {
    let open = &app.session.overlays.open;
    open.iter().position(|spec| spec.kind == OverlayKind::Hover)
}

/// A drag, a menu or another overlay is in the way: no card opens.
fn blocked(app: &App) -> bool {
    let panel = &app.session.panel;
    app.session.gesture.is_some()
        || panel.menu.is_some()
        || panel.open.is_some()
        || (app.session.overlays.open.iter()).any(|spec| spec.kind != OverlayKind::Hover)
}

/// The person is busy in the open card: a field of it has the keys, a menu
/// is open, or something opened over it. It does not close by the pointer.
fn held(app: &App, at: usize) -> bool {
    let panel = &app.session.panel;
    app.session
        .editing
        .as_ref()
        .is_some_and(crate::edit::TextEdit::is_field)
        || panel.menu.is_some()
        || panel.open.is_some()
        || at + 1 < app.session.overlays.open.len()
}

fn left(hover: &mut Hover, now: u64) {
    if !hover.on_anchor && !hover.on_card {
        hover.left_at = Some(now);
    }
}

/// The pointer came onto the anchor of `spec`'s card, or left it. A card
/// already open becomes the new one at once.
pub(super) fn anchor(app: &mut App, spec: Option<OverlaySpec>) {
    let now = app.session.now_ms;
    let shown_at = shown(app);
    let blocked = blocked(app);
    let overlays = &mut app.session.overlays;
    let Some(mut spec) = spec else {
        overlays.hover.on_anchor = false;
        overlays.hover.waiting = None;
        left(&mut overlays.hover, now);
        return;
    };
    spec.kind = OverlayKind::Hover;
    overlays.hover.on_anchor = true;
    overlays.hover.left_at = None;
    match shown_at {
        Some(at) => {
            overlays.hover.waiting = None;
            overlays.open[at] = spec;
        }
        None if blocked => overlays.hover.waiting = None,
        None => overlays.hover.waiting = Some((spec, now + OPEN_DELAY_MS)),
    }
}

/// The pointer came onto the open card, or left it.
pub(super) fn card(app: &mut App, on: bool) {
    let now = app.session.now_ms;
    let hover = &mut app.session.overlays.hover;
    hover.on_card = on;
    if on {
        hover.left_at = None;
    } else {
        left(hover, now);
    }
}

/// Opens the card the pointer has rested long enough for, and closes the
/// one it has been gone from long enough.
pub(crate) fn on_tick(app: &mut App) {
    let now = app.session.now_ms;
    let due = (app.session.overlays.hover.waiting.as_ref()).is_some_and(|(_, at)| now >= *at);
    if due
        && let Some((spec, _)) = app.session.overlays.hover.waiting.take()
        && !blocked(app)
    {
        app.session.overlays.open.push(spec);
    }
    let Some(at) = shown(app) else {
        let hover = &mut app.session.overlays.hover;
        hover.on_card = false;
        hover.left_at = None;
        return;
    };
    let gone =
        (app.session.overlays.hover.left_at).is_some_and(|left| now >= left + CLOSE_DELAY_MS);
    if gone && !held(app, at) {
        app.session.overlays.open.remove(at);
        app.session.overlays.hover.left_at = None;
    }
}

/// A press on the canvas closes the card.
pub(crate) fn close(app: &mut App) {
    if let Some(at) = shown(app) {
        app.session.overlays.open.remove(at);
    }
    app.session.overlays.hover = Hover::default();
}
