//! Where the window's close, minimize and zoom buttons go: beside the
//! block at the window's top-left, centred on its row, unless the layout
//! puts them somewhere of its own or hides them.

use super::look::TrafficLights;
use super::node::NodeKind;
use super::solve::Placed;

/// The first button's corner, in points from the corner of the block the
/// buttons sit in: centred on a [`super::TAB_ROW`] tall row.
pub const LIGHTS_INSET: (f32, f32) = (14.0, 13.0);

/// The first button's corner, in points from the window's top-left, for a
/// layout whose look says `lights` laid out as `placed`, or `None` while
/// they are hidden. Where the app puts them is [`LIGHTS_INSET`] into the
/// topmost, then leftmost, block shown: the sidebar while it reaches the
/// window's top, else the tab row, wherever the layout's padding puts it.
pub fn traffic_lights_at(lights: TrafficLights, placed: &[Placed<'_>]) -> Option<(f32, f32)> {
    match lights {
        TrafficLights::Hidden(_) => None,
        TrafficLights::At { x, y } => Some((x, y)),
        TrafficLights::Native => {
            let corner = (placed.iter())
                .filter(|placed| {
                    placed.node.kind == NodeKind::Block
                        && placed.frame.width > 0.0
                        && placed.frame.height > 0.0
                })
                .map(|placed| (placed.frame.y, placed.frame.x))
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)))
                .map_or((0.0, 0.0), |(y, x)| (x, y));
            Some((corner.0 + LIGHTS_INSET.0, corner.1 + LIGHTS_INSET.1))
        }
    }
}
