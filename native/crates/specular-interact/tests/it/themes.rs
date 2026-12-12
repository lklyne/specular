//! Themes (ADR 0063): a theme folder's own mods are found before the mods
//! folder's under a name that cannot clash, its colours are the look its
//! layout starts from, and a folder wins over a layout file of its name.

use std::collections::{BTreeMap, BTreeSet};

use specular_interact::{Layout, Overlay, Region, ThemeBundle, ThemeChoice, ThemeFile};

const LAYOUT: &str = r#"{ "type": "column", "id": "root",
  "toast": { "mod": "toast" }, "share": { "mod": "share" },
  "children": [
    { "id": "tabs", "type": "block", "content": { "mod": "tabs" } },
    { "id": "sidebar", "type": "block", "content": { "mod": "sidebar" } },
    { "id": "canvas", "type": "block", "content": "canvas" } ] }"#;

#[test]
fn a_themes_own_mods_are_found_first_and_its_colours_are_its_look() {
    let own: BTreeSet<String> = ["tabs", "toast"].map(str::to_owned).into();
    let layout = Layout::parse(LAYOUT).expect("a layout");
    let bundle = ThemeBundle {
        layout,
        colors: Some(ThemeFile::default()),
        mods: own,
    };
    let mut layouts = BTreeMap::from([("retro".to_owned(), Layout::classic())]);
    let mut themes = BTreeMap::from([(
        "retro".to_owned(),
        ThemeFile {
            font: Some("Old".to_owned()),
            ..ThemeFile::default()
        },
    )]);
    bundle.merge_into("retro", &mut layouts, &mut themes);

    let drawn = &layouts["retro"];
    assert_eq!(
        drawn.fill(Region::Tabs),
        Some("retro/tabs"),
        "its own tab row"
    );
    assert_eq!(
        drawn.fill(Region::Sidebar),
        Some("sidebar"),
        "the shared sidebar"
    );
    assert_eq!(
        drawn.overlay(Overlay::Toast).fill.as_deref(),
        Some("retro/toast")
    );
    assert_eq!(drawn.overlay(Overlay::Share).fill.as_deref(), Some("share"));
    assert_eq!(
        drawn.look.theme,
        Some(ThemeChoice::One("retro".to_owned())),
        "a layout naming no colours takes its theme's"
    );
    assert_eq!(
        themes["retro"],
        ThemeFile::default(),
        "the folder's colours win"
    );

    let named =
        Layout::parse(&LAYOUT.replace(r#""id": "root","#, r#""id": "root", "theme": "dark","#))
            .expect("a layout")
            .in_theme("retro", true, &BTreeSet::new());
    assert_eq!(named.look.theme, Some(ThemeChoice::One("dark".to_owned())));
}
