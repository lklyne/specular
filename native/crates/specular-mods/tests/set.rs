//! The mods a layout names, as the window keeps them: loaded with their
//! props, a mod that fails shown as failed with `<name>.error` beside it,
//! and loaded once its files are fixed, with that file taken away. A save
//! that breaks a running mod keeps it running and writes the file too.

use std::rc::Rc;

use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use specular_interact::{Layout, Overlay, RegionNode};
use specular_mods::{Hosting, ModCopy, ModHost, ModSet, Placed, RunError, shipped};

struct Quiet;

impl ModHost for Quiet {
    fn run(&self, _: &str, _: &Value) -> Result<Value, RunError> {
        Ok(Value::Null)
    }
    fn commands(&self) -> Value {
        json!([])
    }
    fn notify(&self, _: &str, _: &str) {}
}

const BROKEN: &str =
    "import { View } from \"gpui-kit\";\nexport default class B extends View { render( }\n";
const FIXED: &str = "import { View, div } from \"gpui-kit\";\nexport default class B extends View { render() { return div().child(\"dock\"); } }\n";

#[gpui::test]
fn a_mod_that_fails_says_why_until_its_files_are_fixed(cx: &mut TestAppContext) {
    let mods = std::env::temp_dir().join(format!("specular-mods-set-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&mods);
    shipped::install(&mods).expect("installed");
    let dock = mods.join("dock");
    std::fs::create_dir_all(&dock).expect("dock mod");
    std::fs::write(dock.join("mod.json"), r#"{ "api": 1, "title": "Dock" }"#).expect("manifest");
    std::fs::write(dock.join("main.js"), BROKEN).expect("main.js");

    let mut layout = Layout::shipped();
    *layout.overlay_mut(Overlay::Dock) = RegionNode {
        fill: Some("dock".to_owned()),
        ..RegionNode::default()
    };
    let copies = ModCopy::of_layout(&layout);
    let mut set = ModSet::new(mods.clone(), Hosting::new(Rc::new(Quiet)));
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    vcx.update(|window, cx| set.sync(&copies, window, cx));
    vcx.update(|_, cx| {
        assert!(matches!(set.placed("toolbar", cx), Some(Placed::View(_))));
        assert!(matches!(set.placed("dock", cx), Some(Placed::Failed(_))));
    });
    assert!(
        shipped::error_file(&dock).is_file(),
        "dock.error is written"
    );
    assert_eq!(
        set.hosting().revisions.borrow().get("mods/toolbar/props"),
        Some(&json!({ "hidden": [], "background": "toolbar" })),
        "the layout's props are published, with the block's background"
    );
    assert_eq!(
        set.hosting().revisions.borrow().get("mods/sidebar/props"),
        Some(&json!({ "material": "sidebar" })),
        "a block's material reaches its mod's props"
    );

    // A save that fixes it loads it.
    std::thread::sleep(specular_mods::SOURCE_POLL);
    std::fs::write(dock.join("main.js"), FIXED).expect("fix");
    let changed = vcx.update(|window, cx| set.sync(&copies, window, cx));
    assert!(changed, "the fixed mod loads");
    vcx.update(|_, cx| assert!(matches!(set.placed("dock", cx), Some(Placed::View(_)))));
    assert!(
        !shipped::error_file(&dock).exists(),
        "dock.error is taken away"
    );

    // A save that breaks it keeps the build running and says why.
    std::thread::sleep(specular_mods::SOURCE_POLL);
    std::fs::write(dock.join("main.js"), BROKEN).expect("break");
    let changed = vcx.update(|window, cx| set.sync(&copies, window, cx));
    assert!(!changed, "the old build stays");
    vcx.update(|_, cx| assert!(matches!(set.placed("dock", cx), Some(Placed::View(_)))));
    assert!(
        shipped::error_file(&dock).is_file(),
        "dock.error is written on a broken reload"
    );
    // Nothing more to load until it changes again; the next save mends it.
    assert!(!vcx.update(|window, cx| set.sync(&copies, window, cx)));
    std::thread::sleep(specular_mods::SOURCE_POLL);
    std::fs::write(dock.join("main.js"), FIXED).expect("mend");
    assert!(vcx.update(|window, cx| set.sync(&copies, window, cx)));
    assert!(!shipped::error_file(&dock).exists());

    // A copy let go of loads afresh at the next sync, as an overlay does
    // each time it opens.
    set.restart("dock");
    assert!(vcx.update(|window, cx| set.sync(&copies, window, cx)));
    vcx.update(|_, cx| assert!(matches!(set.placed("dock", cx), Some(Placed::View(_)))));
    let _ = std::fs::remove_dir_all(&mods);
}

/// A theme's own mod (ADR 0063) loads from its theme's folder by its
/// qualified name, and one that brings tools is refused with why.
#[gpui::test]
fn a_themes_own_mod_loads_from_its_theme_and_draws_only(cx: &mut TestAppContext) {
    let home = std::env::temp_dir().join(format!("specular-theme-mods-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mods = home.join("mods");
    std::fs::create_dir_all(&mods).expect("mods folder");
    let own = |name: &str, manifest: &str| {
        let dir = home.join("themes/retro/mods").join(name);
        std::fs::create_dir_all(&dir).expect("a theme's mod");
        std::fs::write(dir.join("mod.json"), manifest).expect("manifest");
        std::fs::write(dir.join("main.js"), FIXED).expect("main.js");
        dir
    };
    own("title", r#"{ "api": 1, "title": "Title" }"#);
    let tools = own(
        "pen",
        r#"{ "api": "1.1", "title": "Pen", "tools": [{ "name": "pen", "title": "Pen" }] }"#,
    );
    let copy = |id: &str, name: &str| ModCopy {
        id: id.to_owned(),
        name: name.to_owned(),
        props: Value::Null,
    };
    let copies = [copy("title", "retro/title"), copy("pen", "retro/pen")];
    let mut set = ModSet::new(mods, Hosting::new(Rc::new(Quiet)));
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    vcx.update(|window, cx| set.sync(&copies, window, cx));
    vcx.update(|_, cx| {
        assert!(matches!(set.placed("title", cx), Some(Placed::View(_))));
        assert!(matches!(set.placed("pen", cx), Some(Placed::Failed(why)) if why.contains("theme's own mod")));
    });
    assert!(
        shipped::error_file(&tools).is_file(),
        "pen.error is written"
    );
    let _ = std::fs::remove_dir_all(&home);
}
