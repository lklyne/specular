//! Themes (ADR 0063): one folder, `themes/<name>/`, holding the layout
//! (`layout.json`), its colours when it has its own (`colors.json`), and
//! the skin mods only it draws with (`mods/<mod>/`).
//!
//! A theme's own mods go by a qualified name, `<theme>/<mod>`, so they
//! never clash with a mod of the mods folder: [`Layout::in_theme`] gives a
//! block or an overlay naming `tabs` the theme's `retro/tabs` when the
//! theme has one, and the global `tabs` otherwise. A layout file in
//! `layouts/` is a theme with nothing beside it.

use std::collections::{BTreeMap, BTreeSet};

use super::layout::Layout;
use super::look::{ThemeChoice, ThemeFile};

/// A theme the app ships, compiled in from `themes/<name>/`.
#[derive(Debug, Clone, Copy)]
pub struct ShippedTheme {
    /// Its folder's name.
    pub name: &'static str,
    /// Its `layout.json`.
    pub layout: &'static str,
    /// Its `colors.json`, when it has one.
    pub colors: Option<&'static str>,
    /// Its own mods.
    pub mods: &'static [ShippedThemeMod],
}

/// A mod only a shipped theme draws with.
#[derive(Debug, Clone, Copy)]
pub struct ShippedThemeMod {
    /// Its folder's name inside the theme's `mods/`.
    pub name: &'static str,
    /// Its files, by name, with what each holds.
    pub files: &'static [(&'static str, &'static str)],
}

/// A shipped theme's own mod of `mod.json` and `main.js`, compiled in
/// from `themes/<theme>/mods/<name>/`.
macro_rules! theme_mod {
    ($theme:literal, $name:literal) => {
        ShippedThemeMod {
            name: $name,
            files: &[
                (
                    "mod.json",
                    include_str!(concat!(
                        "../../themes/",
                        $theme,
                        "/mods/",
                        $name,
                        "/mod.json"
                    )),
                ),
                (
                    "main.js",
                    include_str!(concat!(
                        "../../themes/",
                        $theme,
                        "/mods/",
                        $name,
                        "/main.js"
                    )),
                ),
            ],
        }
    };
}

/// Every theme the app ships. The first is the one shown when none was
/// picked.
pub const SHIPPED_THEMES: &[ShippedTheme] = &[
    ShippedTheme {
        name: "default",
        layout: include_str!("../../themes/default/layout.json"),
        colors: None,
        mods: &[],
    },
    ShippedTheme {
        name: "classic",
        layout: include_str!("../../themes/classic/layout.json"),
        colors: None,
        mods: &[],
    },
    ShippedTheme {
        name: "studio",
        layout: include_str!("../../themes/studio/layout.json"),
        colors: Some(include_str!("../../themes/studio/colors.json")),
        mods: &[],
    },
    ShippedTheme {
        name: "retro",
        layout: include_str!("../../themes/retro/layout.json"),
        colors: Some(include_str!("../../themes/retro/colors.json")),
        mods: &[theme_mod!("retro", "title")],
    },
];

/// The name the mod `name` of the theme `theme` goes by: `<theme>/<name>`.
pub fn private_mod(theme: &str, name: &str) -> String {
    format!("{theme}/{name}")
}

/// The theme and the mod a qualified name names, or `None` for a mod of
/// the mods folder.
pub fn split_private(name: &str) -> Option<(&str, &str)> {
    name.split_once('/')
}

/// What the shell read of one theme folder.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeBundle {
    /// Its layout.
    pub layout: Layout,
    /// Its colours, when it has its own.
    pub colors: Option<ThemeFile>,
    /// The names of its own mods.
    pub mods: BTreeSet<String>,
}

impl ThemeBundle {
    /// The shipped theme as compiled in, or `None` when it does not read.
    pub fn shipped(theme: &ShippedTheme) -> Option<Self> {
        Some(Self {
            layout: Layout::parse(theme.layout).ok()?,
            colors: theme
                .colors
                .and_then(|text| serde_json::from_str(text).ok()),
            mods: theme.mods.iter().map(|mod_| mod_.name.to_owned()).collect(),
        })
    }

    /// Puts the theme `name` among `layouts` and `themes`, over what has
    /// that name there: its layout as drawn, with its own mods qualified
    /// and its colours under its own name.
    pub fn merge_into(
        self,
        name: &str,
        layouts: &mut BTreeMap<String, Layout>,
        themes: &mut BTreeMap<String, ThemeFile>,
    ) {
        let layout = self
            .layout
            .in_theme(name, self.colors.is_some(), &self.mods);
        layouts.insert(name.to_owned(), layout);
        if let Some(colors) = self.colors {
            themes.insert(name.to_owned(), colors);
        }
    }
}

impl Layout {
    /// The layout as the theme `theme` draws it: a mod among `mods`, the
    /// theme's own, goes by its qualified name, and a layout that names no
    /// colours takes the theme's own when it has some (`colors`).
    #[must_use]
    pub fn in_theme(mut self, theme: &str, colors: bool, mods: &BTreeSet<String>) -> Self {
        if colors && self.look.theme.is_none() {
            self.look.theme = Some(ThemeChoice::One(theme.to_owned()));
        }
        if mods.is_empty() {
            return self;
        }
        let qualify = |name: &mut String| {
            if mods.contains(name.as_str()) {
                *name = private_mod(theme, name);
            }
        };
        self.root.rename_mods(&qualify);
        for overlay in super::Overlay::ALL {
            if let Some(name) = &mut self.overlay_mut(overlay).fill {
                qualify(name);
            }
        }
        self
    }
}
