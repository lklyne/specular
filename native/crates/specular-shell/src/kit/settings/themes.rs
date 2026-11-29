//! The Appearance page's theme tiles (ADR 0063): each theme's regions drawn
//! small in its own colours, its title under them, a ring round the one in
//! force. A click switches to it.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, App, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px, relative,
};
use serde_json::Value;
use specular_interact::{ThemeTile, TilePreview};

use crate::look;
use crate::theme;

/// A tile's schematic, in points: the window's proportions.
const TILE_WIDTH: f32 = 156.0;
const TILE_HEIGHT: f32 = 100.0;

/// `fill` in the colours of `preview`: a literal, a colour the theme
/// renames, the app's own for the theme's appearance, or the canvas.
fn color(preview: &TilePreview, fill: &str) -> Hsla {
    if fill == "canvas" {
        return theme::of_scene(specular_scene::Colors::of(preview.appearance).canvas);
    }
    let own = specular_mods::chrome_colors(preview.appearance);
    let named = |name: &str| {
        (preview.colors.get(name).map(String::as_str))
            .or_else(|| own.get(name).and_then(Value::as_str))
            .and_then(look::hex)
    };
    let rgba = look::hex(fill)
        .or_else(|| named(fill))
        .or_else(|| named("toolbar"));
    theme::solid(rgba.unwrap_or(0x8080_80ff))
}

fn schematic(preview: &TilePreview) -> impl IntoElement + use<> {
    let blocks = preview.blocks.iter().map(|block| {
        div()
            .absolute()
            .left(relative(block.x))
            .top(relative(block.y))
            .w(relative(block.width))
            .h(relative(block.height))
            .bg(color(preview, &block.fill))
    });
    div()
        .relative()
        .w(px(TILE_WIDTH))
        .h(px(TILE_HEIGHT))
        .rounded(px(6.0))
        .overflow_hidden()
        .bg(color(preview, &preview.background))
        .children(blocks)
}

fn tile(tile: &ThemeTile, cx: &App) -> impl IntoElement + use<> {
    let action = tile.action.clone();
    let title = div()
        .text_size(px(12.0))
        .child(SharedString::from(tile.title.clone()));
    let title = if tile.active {
        title.font_weight(gpui_kit::FontWeight::SEMIBOLD)
    } else {
        title.text_color(theme::tinted(theme::text_muted()))
    };
    let ring = if tile.active {
        cx.theme().ring
    } else {
        cx.theme().border
    };
    div()
        .id(SharedString::from(tile.control.as_str().to_owned()))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .cursor_pointer()
        .child(
            div()
                .p(px(2.0))
                .rounded(px(8.0))
                .border(px(if tile.active { 2.0 } else { 1.0 }))
                .border_color(ring)
                .child(schematic(&tile.preview)),
        )
        .child(title)
        .child(
            div()
                .text_size(px(11.0))
                .text_color(theme::tinted(theme::text_muted()))
                .child(SharedString::from(if tile.custom {
                    format!("Custom · {}", tile.name)
                } else {
                    "Built in".to_owned()
                })),
        )
        .on_click(move |_, window, _| super::send(&action, window))
}

/// Every theme as a tile, in rows that wrap.
pub(super) fn tiles(tiles: &[ThemeTile], _: &mut Window, cx: &mut App) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .gap(px(14.0))
        .w_full()
        .children(tiles.iter().map(|model| tile(model, cx)))
        .into_any_element()
}
