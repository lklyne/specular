//! What the blocks beside the sidebar draw while it slides open or shut.
//!
//! The app shows or hides the sidebar at once, so the panels' content is
//! already as it will be at rest: a tab row that has given the window
//! buttons' room and the sidebar's toggle to the sidebar, or taken them
//! back. The window draws that content where the slide has it, so the
//! tabs glide with the card's edge from where they were to where they
//! come to rest.

use gpui_kit::{AnyElement, IntoElement as _, ParentElement as _, Styled as _, div, px};
use specular_interact::{Placed, Region, Shown};

/// How much further right the first tab starts for the window buttons'
/// room in the tab row.
const LIGHTS_ROOM: f32 = 74.0;
/// And for the sidebar's toggle there.
const TOGGLE_ROOM: f32 = 36.0;

/// Whether the sidebar among `placed` has no block above it, so it, not
/// the tab row, holds the window buttons and its own toggle when open.
fn sidebar_holds_title(placed: &[Placed<'_>]) -> bool {
    let block = |placed: &&Placed<'_>| placed.node.content.is_some() && placed.frame.height > 0.0;
    (placed.iter())
        .find(|placed| placed.node.is(Region::Sidebar.name()))
        .is_some_and(|sidebar| {
            (placed.iter().filter(block)).all(|placed| placed.frame.y >= sidebar.frame.y)
        })
}

/// How far right of its block's left edge the tab row's content starts
/// while the sidebar is `open` by a share of its width, so the first tab
/// moves evenly between its two places. The row holds the window buttons
/// (`lights`) and the sidebar's `toggle` only while the sidebar is shut.
pub(super) fn tabs_shift(
    placed: &[Placed<'_>],
    shown: Shown,
    (lights, toggle): (bool, bool),
    open: f32,
) -> f32 {
    if !sidebar_holds_title(placed) {
        return 0.0;
    }
    let room =
        f32::from(u8::from(lights)) * LIGHTS_ROOM + f32::from(u8::from(toggle)) * TOGGLE_ROOM;
    if shown.sidebar {
        // Opening: the content has no room at its start.
        room * (1.0 - open)
    } else {
        -room * open
    }
}

/// The tab row's `content` in a block `width` across, starting `shift`
/// from the block's left edge and ending at its right one. What is left
/// of the block is cut off.
pub(super) fn shifted(content: AnyElement, shift: f32, width: f32) -> AnyElement {
    let moved = div()
        .absolute()
        .left(px(shift))
        .top_0()
        .w(px((width - shift).max(0.0)))
        .h_full()
        .child(content);
    div()
        .size_full()
        .overflow_hidden()
        .child(moved)
        .into_any_element()
}

/// The sidebar's `content` while its block slides open or shut: at the
/// `size` it has wholly open and held to the block's left edge, so nothing
/// in it moves and the card's edge uncovers it.
pub(super) fn uncovered(content: AnyElement, (width, height): (f32, f32)) -> AnyElement {
    let whole = div()
        .absolute()
        .left_0()
        .top_0()
        .w(px(width))
        .h(px(height))
        .child(content);
    div()
        .size_full()
        .overflow_hidden()
        .child(whole)
        .into_any_element()
}
