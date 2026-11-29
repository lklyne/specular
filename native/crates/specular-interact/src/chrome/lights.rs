//! Where the window's close, minimize and zoom buttons go: one place for
//! each layout, whatever is shown. The layout's rows meet them there.

use super::look::TrafficLights;

/// The first button's corner, in points from the window's top-left, where
/// the app puts it: centred on a [`super::TAB_ROW`] tall row at the window's
/// top-left corner.
pub const LIGHTS_INSET: (f32, f32) = (14.0, 13.0);

/// The first button's corner, in points from the window's top-left, for a
/// layout whose look says `lights`, or `None` while they are hidden.
pub const fn traffic_lights_at(lights: TrafficLights) -> Option<(f32, f32)> {
    match lights {
        TrafficLights::Hidden(_) => None,
        TrafficLights::At { x, y } => Some((x, y)),
        TrafficLights::Native => Some(LIGHTS_INSET),
    }
}
