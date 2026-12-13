//! The peer cursors: everyone else in the live room, each an arrow in
//! their colour with their name on a chip beside it (ADR 0066). They keep
//! their pixel size at any zoom and sit under the agent cursors.

use specular_interact::{InspectPopover, PeerCursor};

use super::frame::Frame;
use super::presence::draw_arrow;
use crate::{Color, FontFamily, Item, Point, Rect, RectDraw, Scene, TextRun, VerticalAlign};

/// The chip's top-left corner from the tip.
const CHIP_OFFSET: (f32, f32) = (10.0, 14.0);
const CHIP_HEIGHT: f32 = 18.0;
const CHIP_PADDING: f32 = 6.0;
const CHIP_RADIUS: f32 = 4.0;
/// The arrow's reach from its tip, for culling.
const ARROW_REACH: (f32, f32) = (12.0, 16.0);

pub(super) fn draw(frame: &Frame<'_>, scene: &mut Scene) {
    for cursor in frame.app.peer_cursors() {
        draw_cursor(frame, &cursor, scene);
    }
}

fn draw_cursor(frame: &Frame<'_>, cursor: &PeerCursor, scene: &mut Scene) {
    let tip = frame.screen_point(cursor.at);
    let width = InspectPopover::text_width(&cursor.name) + 2.0 * CHIP_PADDING;
    let chip = Rect::new(
        tip.x + CHIP_OFFSET.0,
        tip.y + CHIP_OFFSET.1,
        width,
        CHIP_HEIGHT,
    );
    let reach = Rect::new(
        tip.x,
        tip.y,
        (chip.x + chip.width - tip.x).max(ARROW_REACH.0),
        (chip.y + chip.height - tip.y).max(ARROW_REACH.1),
    );
    if !frame.sees_screen(reach) {
        return;
    }
    let [r, g, b] = cursor.color;
    let color = Color::rgba(r, g, b, 255);
    draw_arrow(tip, color, Color::WHITE, scene);
    scene.push(Item::screen(
        RectDraw::filled(chip, color).with_corner_radius(CHIP_RADIUS),
    ));
    scene.push(Item::screen(TextRun {
        family: FontFamily::Monospace,
        line_height: InspectPopover::LINE,
        box_height: Some(CHIP_HEIGHT),
        vertical_align: VerticalAlign::Middle,
        ..TextRun::new(
            cursor.name.clone(),
            Point::new(chip.x + CHIP_PADDING, chip.y),
            InspectPopover::FONT_SIZE,
            Color::WHITE,
        )
    }));
}
