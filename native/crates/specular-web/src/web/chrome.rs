//! The palette's half of [`WebViewer`]: the models as JSON for
//! `web/chrome.js` to draw, the presses, commands and fields it sends back,
//! and the app's glyphs and colours as it paints them.

use specular_interact::{Appearance, Icon, PaintRole, Palette};
use specular_scene::{Color, icon_svg, panel_color};
use wasm_bindgen::prelude::*;

use super::{WebViewer, error};

fn appearance(dark: bool) -> Appearance {
    if dark {
        Appearance::Dark
    } else {
        Appearance::Light
    }
}

fn palette(name: &str) -> Palette {
    if name == "vivid" {
        Palette::Vivid
    } else {
        Palette::Soft
    }
}

fn role(name: &str) -> PaintRole {
    if name == "ink" {
        PaintRole::Ink
    } else {
        PaintRole::Fill
    }
}

/// `#rrggbb`, as CSS writes a colour.
fn parse_hex(text: &str) -> Option<Color> {
    let hex = text.strip_prefix('#')?;
    let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    Some(Color::rgb(channel(0)?, channel(2)?, channel(4)?))
}

fn css(color: Color) -> String {
    format!(
        "rgb({} {} {} / {:.3})",
        color.r,
        color.g,
        color.b,
        f32::from(color.a) / 255.0
    )
}

/// A model's stored colour (its JSON) resolved for a panel.
fn resolved(color: &str, palette_name: &str, role_name: &str, dark: bool) -> Option<Color> {
    let color: specular_doc::Color = serde_json::from_str(color).ok()?;
    Some(panel_color(
        &color,
        palette(palette_name),
        role(role_name),
        appearance(dark),
    ))
}

#[wasm_bindgen]
impl WebViewer {
    /// The palette as JSON, when it changed since the last call: see
    /// [`Viewer::chrome_model`](crate::Viewer::chrome_model).
    pub fn chrome(&mut self) -> Option<String> {
        self.viewer.chrome()
    }

    /// Presses the palette's control `id`. Returns whether it is one the
    /// palette shows.
    pub fn press(&mut self, id: &str) -> bool {
        self.viewer.press(id)
    }

    /// Runs the app's command `name` with `args` (JSON), when the link
    /// may. Returns whether it ran.
    pub fn run(&mut self, name: &str, args: &str) -> Result<bool, JsValue> {
        let args = if args.is_empty() {
            serde_json::Value::Null
        } else {
            serde_json::from_str(args).map_err(error)?
        };
        Ok(self.viewer.run_command(name, &args))
    }

    /// The field `id` was left with `text` in it.
    pub fn submit_field(&mut self, id: &str, text: &str) {
        self.viewer.submit_field(id, text);
    }

    /// The field `id` was left with nothing to send.
    pub fn field_closed(&mut self, id: &str) {
        self.viewer.field_closed(id);
    }

    /// The context menu closed with nothing picked.
    pub fn menu_closed(&mut self) {
        self.viewer.menu_closed();
    }

    /// The field the app asked to be given the keys, once.
    pub fn take_edit_field(&mut self) -> Option<String> {
        self.viewer.take_edit_field()
    }

    /// The changes made here to the server's comments since the last call,
    /// as a JSON array of `{ change: "status", id, status }` and
    /// `{ change: "deleted", id }`.
    pub fn take_guest_changes(&mut self) -> Result<String, JsValue> {
        serde_json::to_string(&self.viewer.take_guest_changes()).map_err(error)
    }

    /// The glyph `icon` (a model's JSON for it) as an SVG document, drawn
    /// in `current` (`#rrggbb`), with the glyph's own colour `tint` (a
    /// model's JSON) from `palette` (`soft` or `vivid`) as `role` (`fill`
    /// or `ink`) uses it. `on` is whether its control is on.
    pub fn icon_svg(
        icon: &str,
        current: &str,
        tint: Option<String>,
        palette_name: &str,
        role_name: &str,
        on: bool,
        dark: bool,
    ) -> Option<String> {
        let icon: Icon = serde_json::from_str(icon).ok()?;
        let current = parse_hex(current)?;
        let tint = tint.and_then(|tint| resolved(&tint, palette_name, role_name, dark));
        Some(icon_svg(icon, current, tint, on, appearance(dark)))
    }

    /// A model's colour (its JSON) as CSS, as a swatch paints it.
    pub fn paint(color: &str, palette_name: &str, role_name: &str, dark: bool) -> Option<String> {
        resolved(color, palette_name, role_name, dark).map(css)
    }
}
