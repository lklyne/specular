//! The Appearance page's model (ADR 0063): every theme as a tile, drawn as
//! a small schematic of its layout's regions in its own colours, and the
//! light, dark or system choice beside them.

use std::collections::BTreeMap;

use serde_json::Value;

use super::{SettingChoice, SettingOption};
use crate::chrome::{Content, Frame, Layout, SHIPPED_THEMES, Shown, Toggles, place};
use crate::panel::ControlId;
use crate::{Action, App, Appearance, LayoutAction, Theme};

/// The window a tile's schematic is laid out in, in points.
const TILE_WINDOW: Frame = Frame::sized(1200.0, 780.0);

/// A theme the person can pick.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeTile {
    /// The theme's name, which `layout.switch` takes.
    pub name: String,
    /// The control's name, `settings.theme.<name>`.
    pub control: ControlId,
    /// What it is called: its layout's title, else its name.
    pub title: String,
    /// Whether it is the person's own, not one the app ships.
    pub custom: bool,
    /// Whether it is the theme in force.
    pub active: bool,
    /// Switches to it.
    pub action: Action,
    /// Its schematic.
    pub preview: TilePreview,
}

/// A theme's regions in its colours, with nothing drawn in them.
#[derive(Debug, Clone, PartialEq)]
pub struct TilePreview {
    /// Light or dark: what the theme pins, else what is drawn now.
    pub appearance: Appearance,
    /// The colours the theme renames, by name, over the app's own for
    /// [`Self::appearance`].
    pub colors: BTreeMap<String, String>,
    /// Behind every block: a colour's name or `#rrggbb[aa]`.
    pub background: String,
    /// Its blocks, parents first.
    pub blocks: Vec<TileBlock>,
}

/// One region of a schematic, in fractions of the tile.
#[derive(Debug, Clone, PartialEq)]
pub struct TileBlock {
    /// Its left edge, 0 to 1.
    pub x: f32,
    /// Its top edge, 0 to 1.
    pub y: f32,
    /// Its width, 0 to 1.
    pub width: f32,
    /// Its height, 0 to 1.
    pub height: f32,
    /// A colour's name or `#rrggbb[aa]`; `canvas` is the canvas.
    pub fill: String,
}

/// The Appearance page.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemesPane {
    /// Every theme: the app's own, then the person's, each in name order.
    pub tiles: Vec<ThemeTile>,
    /// Light, dark, or the system's.
    pub appearance: SettingChoice,
}

/// The Appearance page for `app` as it is now.
pub(crate) fn themes_pane(app: &App) -> ThemesPane {
    let system = app.theme.appearance();
    let themes = &app.chrome.themes;
    let shipped = |name: &str| SHIPPED_THEMES.iter().any(|theme| theme.name == name);
    let mut tiles: Vec<ThemeTile> = (app.layouts())
        .map(|(name, layout)| ThemeTile {
            name: name.to_owned(),
            custom: !shipped(name),
            control: ControlId::from(format!("settings.theme.{name}")),
            title: layout.title.clone().unwrap_or_else(|| name.to_owned()),
            active: name == app.layout_name(),
            action: Action::Layout(LayoutAction::Switch(Some(name.to_owned()))),
            preview: TilePreview {
                appearance: layout.look.appearance(system, themes).unwrap_or(system),
                colors: layout.look.resolve(system, themes).colors,
                background: paint(layout.look.background.as_ref()).unwrap_or("toolbar".into()),
                blocks: blocks(layout),
            },
        })
        .collect();
    // The app's own first, then the person's, each in name order.
    tiles.sort_by_key(|tile| tile.custom);
    let option = |name, label, theme: Theme| SettingOption {
        name,
        label,
        on: app.theme() == theme,
        action: Action::SetTheme(theme),
    };
    ThemesPane {
        tiles,
        appearance: SettingChoice {
            label: "Appearance",
            detail: "Light, dark, or as the system is. A theme with its own appearance keeps it.",
            options: vec![
                option("settings.appearance.system", "System", Theme::System),
                option("settings.appearance.light", "Light", Theme::Light),
                option("settings.appearance.dark", "Dark", Theme::Dark),
            ],
        },
    }
}

/// A paint a tile can show: a colour's name or a literal. A gradient shows
/// as its first colour.
fn paint(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) => Some(text.clone()),
        Value::Object(fields) => fields
            .get("gradient")
            .and_then(|stops| stops.get(0))
            .and_then(Value::as_str)
            .map(str::to_owned),
        _ => None,
    }
}

/// The blocks `layout` shows with the sidebar open and the tools docked,
/// each with the paint it shows.
fn blocks(layout: &Layout) -> Vec<TileBlock> {
    let shown = Shown {
        covers: true,
        sidebar: true,
        tools_docked: true,
        item_dock: false,
        chat: None,
        sidebar_width: None,
        sidebar_slide: None,
    };
    let (width, height) = (TILE_WINDOW.width, TILE_WINDOW.height);
    (place(layout, &Toggles::default(), shown, TILE_WINDOW).into_iter())
        .filter_map(|placed| {
            let node = placed.node;
            let fill = paint(node.background.as_ref()).or_else(|| match &node.content {
                Some(Content::Canvas) => Some("canvas".to_owned()),
                Some(Content::Mod { .. } | Content::Panel(_)) => Some(
                    match node.id.as_deref() {
                        Some("sidebar" | "chat") => "sidebar",
                        _ => "toolbar",
                    }
                    .to_owned(),
                ),
                None => None,
            })?;
            let frame = placed.frame;
            Some(TileBlock {
                x: frame.x / width,
                y: frame.y / height,
                width: frame.width / width,
                height: frame.height / height,
                fill,
            })
        })
        .collect()
}
