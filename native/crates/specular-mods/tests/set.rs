//! The mods a layout names, as the window keeps them: loaded with their
//! props, a mod that fails shown as failed with `<name>.error` beside it,
//! and loaded once its files are fixed, with that file taken away. A save
//! that breaks a running mod keeps it running and writes the file too. A
//! sidebar block whose mod never loaded shows the shipped sidebar.

use std::path::Path;
use std::rc::Rc;

use gpui::{AnyView, ParentElement as _, TestAppContext, VisualTestContext, div, point, px, size};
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
const THROWS: &str = "import { View } from \"gpui-kit\";\nexport default class B extends View { render() { throw new Error(\"no rows\"); } }\n";

/// Draws a frame as the window does: the block `id` and, out of sight, the
/// copies on trial. Then brings the set in step with `copies`, as the next
/// frame does.
fn draw_then_sync(set: &mut ModSet, copies: &[ModCopy], id: &str, vcx: &mut VisualTestContext) {
    draw(set, id, vcx);
    vcx.update(|window, cx| set.sync(copies, window, cx));
}

/// Draws a frame as the window does: the block `id` and, out of sight, the
/// copies on trial.
fn draw(set: &ModSet, id: &str, vcx: &mut VisualTestContext) {
    let views: Vec<AnyView> = vcx.update(|_, cx| {
        let mut views = set.trials(cx);
        if let Some(Placed::View(view)) = set.placed(id, cx) {
            views.push(view);
        }
        views
    });
    vcx.draw(
        point(px(0.0), px(0.0)),
        size(px(256.0), px(600.0)),
        |_, _| div().children(views),
    );
}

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
        assert!(matches!(
            set.placed("dock", cx),
            Some(Placed::Failed { name: "dock", .. })
        ));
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
        stand_in: None,
    };
    let copies = [copy("title", "retro/title"), copy("pen", "retro/pen")];
    let mut set = ModSet::new(mods, Hosting::new(Rc::new(Quiet)));
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    vcx.update(|window, cx| set.sync(&copies, window, cx));
    vcx.update(|_, cx| {
        assert!(matches!(set.placed("title", cx), Some(Placed::View(_))));
        assert!(matches!(set.placed("pen", cx), Some(Placed::Failed { error, .. }) if error.contains("theme's own mod")));
    });
    assert!(
        shipped::error_file(&tools).is_file(),
        "pen.error is written"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// Each way a sidebar block's mod can fail its first load, and what the
/// block shows: the shipped sidebar with a stand-in to name in a notice,
/// until the mod is fixed and swaps in; or, when even the shipped sidebar
/// cannot be had, why the mod failed, naming the mod.
#[gpui::test]
fn a_sidebar_mod_that_never_loaded_shows_the_shipped_sidebar(cx: &mut TestAppContext) {
    // A layout whose sidebar block names `name`, and nothing else.
    let sidebar_of = |name: &str| -> Layout {
        Layout::parse(&format!(
        r#"{{ "type": "row", "children": [
            {{ "id": "sidebar", "type": "block", "size": {{ "px": 256 }}, "content": {{ "mod": "{name}" }} }},
            {{ "id": "canvas", "type": "block", "content": "canvas" }} ] }}"#
    ))
    .expect("layout")
    };
    let home = std::env::temp_dir().join(format!("specular-stand-in-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mods = home.join("mods");
    shipped::install(&mods).expect("installed");
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    let shows_shipped = |set: &ModSet, vcx: &mut VisualTestContext, name: &str| {
        vcx.update(|_, cx| assert!(matches!(set.placed("sidebar", cx), Some(Placed::View(_)))));
        let stand_ins = set.stand_ins();
        assert_eq!(stand_ins.len(), 1, "{stand_ins:?}");
        assert_eq!(
            (stand_ins[0].block.as_str(), stand_ins[0].name.as_str()),
            ("sidebar", name)
        );
        assert_eq!(stand_ins[0].shown, "sidebar");
        let error_file = shipped::error_file(&mods.join(name));
        assert_eq!(stand_ins[0].error_file, error_file.display().to_string());
        assert!(error_file.is_file(), "{name}.error is written");
    };

    // A layout naming a mod that is not there.
    let copies = ModCopy::of_layout(&sidebar_of("mine"));
    assert_eq!(
        copies[0].stand_in.as_ref().map(|it| it.name),
        Some("sidebar")
    );
    let mut set = ModSet::new(mods.clone(), Hosting::new(Rc::new(Quiet)));
    assert!(vcx.update(|window, cx| set.sync(&copies, window, cx)));
    shows_shipped(&set, &mut vcx, "mine");

    // The clone appears with a syntax error: still the stand-in.
    let mine = mods.join("mine");
    std::fs::create_dir_all(&mine).expect("mine");
    let manifest = r#"{ "api": "1.2", "title": "Mine", "cloned_from": "sidebar" }"#;
    std::fs::write(mine.join("mod.json"), manifest).expect("manifest");
    std::fs::write(mine.join("main.js"), BROKEN).expect("main.js");
    std::thread::sleep(specular_mods::SOURCE_POLL);
    vcx.update(|window, cx| set.sync(&copies, window, cx));
    shows_shipped(&set, &mut vcx, "mine");
    let why = std::fs::read_to_string(shipped::error_file(&mine)).expect("mine.error");
    assert!(why.contains("`mine`"), "the error names the mod: {why}");

    // A save that fixes it swaps it in and takes the stand-in away.
    std::thread::sleep(specular_mods::SOURCE_POLL);
    std::fs::write(mine.join("main.js"), FIXED).expect("fix");
    assert!(vcx.update(|window, cx| set.sync(&copies, window, cx)));
    draw_then_sync(&mut set, &copies, "sidebar", &mut vcx);
    vcx.update(|_, cx| assert!(matches!(set.placed("sidebar", cx), Some(Placed::View(_)))));
    assert_eq!(set.stand_ins(), []);
    assert!(
        !shipped::error_file(&mine).exists(),
        "mine.error is taken away"
    );

    // The shipped sidebar broken in place: this build's own copy stands in.
    std::fs::write(mods.join("sidebar/main.js"), BROKEN).expect("break the shipped");
    let copies = ModCopy::of_layout(&sidebar_of("sidebar"));
    let mut set = ModSet::new(mods.clone(), Hosting::new(Rc::new(Quiet)));
    vcx.update(|window, cx| set.sync(&copies, window, cx));
    shows_shipped(&set, &mut vcx, "sidebar");

    // No shipped sidebar to be had: why the mod failed, naming the mod.
    let _ = std::fs::remove_dir_all(mods.join(".pristine"));
    std::fs::write(mods.join(".pristine"), "").expect("a file in the way");
    let copies = ModCopy::of_layout(&sidebar_of("gone"));
    let mut set = ModSet::new(mods.clone(), Hosting::new(Rc::new(Quiet)));
    vcx.update(|window, cx| set.sync(&copies, window, cx));
    vcx.update(|_, cx| {
        assert!(matches!(
            set.placed("sidebar", cx),
            Some(Placed::Failed { name: "gone", .. })
        ));
    });
    assert_eq!(set.stand_ins(), []);

    // Only the sidebar's block has a stand-in.
    let mut layout = sidebar_of("sidebar");
    *layout.overlay_mut(Overlay::Dock) = RegionNode {
        fill: Some("gone".to_owned()),
        ..RegionNode::default()
    };
    let dock = ModCopy::of_layout(&layout);
    assert!(
        dock.iter()
            .any(|copy| copy.id == "dock" && copy.stand_in.is_none())
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// The stand-in is this build's own sidebar whatever is already in its
/// folder, `mods/.pristine/sidebar`: a manifest the loader would prefer, an
/// edit, an older build's files. Through a link it is not written at all,
/// and the block says why its mod failed instead.
/// Does something to the stand-in's folder (the first path), given a
/// folder outside the mods folder (the second).
type Spoil = fn(&Path, &Path);

#[gpui::test]
fn the_stand_in_is_this_builds_own_sidebar(cx: &mut TestAppContext) {
    let layout = Layout::parse(
        r#"{ "type": "row", "children": [
            { "id": "sidebar", "type": "block", "size": { "px": 256 }, "content": { "mod": "mine" } },
            { "id": "canvas", "type": "block", "content": "canvas" } ] }"#,
    )
    .expect("layout");
    let copies = ModCopy::of_layout(&layout);
    let shipped = shipped::named("sidebar").expect("the shipped sidebar");
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    let home = std::env::temp_dir().join(format!("specular-pristine-{}", std::process::id()));
    let cases: [(&str, Spoil); 4] = [
        ("a manifest the loader prefers", |pristine, _| {
            std::fs::write(
                pristine.join("gpui-shell.json"),
                r#"{ "entry": "other.js" }"#,
            )
            .expect("manifest");
            std::fs::write(pristine.join("other.js"), BROKEN).expect("other.js");
        }),
        ("an edit", |pristine, _| {
            std::fs::write(pristine.join("main.js"), BROKEN).expect("edit");
        }),
        ("an older build's files", |pristine, _| {
            std::fs::write(pristine.join("main.js"), FIXED).expect("older main.js");
            std::fs::write(pristine.join("mod.json"), r#"{ "api": 1, "title": "Old" }"#)
                .expect("older mod.json");
        }),
        ("a link", |pristine, outside| {
            let top = pristine.parent().expect(".pristine");
            std::fs::remove_dir_all(top).expect("no .pristine");
            std::os::unix::fs::symlink(outside, top).expect("link");
        }),
    ];
    for (case, spoil) in cases {
        let _ = std::fs::remove_dir_all(&home);
        let mods = home.join("mods");
        let outside = home.join("outside");
        std::fs::create_dir_all(&outside).expect("outside");
        shipped::install(&mods).expect("installed");
        let pristine = shipped::write_pristine(&mods, "sidebar")
            .expect("shipped")
            .expect("written");
        spoil(&pristine, &outside);

        let mut set = ModSet::new(mods.clone(), Hosting::new(Rc::new(Quiet)));
        vcx.update(|window, cx| set.sync(&copies, window, cx));
        if case == "a link" {
            vcx.update(|_, cx| {
                assert!(
                    matches!(
                        set.placed("sidebar", cx),
                        Some(Placed::Failed { name: "mine", .. })
                    ),
                    "{case}"
                );
            });
            let written = std::fs::read_dir(&outside).expect("outside").count();
            assert_eq!(written, 0, "{case}: nothing is written through the link");
            continue;
        }
        vcx.update(|_, cx| {
            assert!(
                matches!(set.placed("sidebar", cx), Some(Placed::View(_))),
                "{case}"
            );
        });
        assert_eq!(set.stand_ins().len(), 1, "{case}");
        for left in ["gpui-shell.json", "other.js"] {
            assert!(!pristine.join(left).exists(), "{case}: {left} is gone");
        }
        for file in shipped.files {
            let text = std::fs::read_to_string(pristine.join(file.name)).expect("file");
            assert_eq!(text, file.text, "{case}: {}", file.name);
        }
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// A copy is loaded again when what it is moves: its source, an older file
/// put back included, as soon as a watcher says so, and the shipped mod it
/// falls back to, so an overlay by the sidebar's id does not leave the
/// sidebar block without its stand-in.
#[gpui::test]
fn a_copy_loads_again_when_its_source_or_fallback_moves(cx: &mut TestAppContext) {
    let home = std::env::temp_dir().join(format!("specular-set-moves-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mods = home.join("mods");
    shipped::install(&mods).expect("installed");
    let mine = mods.join("mine");
    std::fs::create_dir_all(&mine).expect("mine");
    let ago = |seconds| std::time::SystemTime::now() - std::time::Duration::from_secs(seconds);
    let write = |text: &str, modified| {
        std::fs::write(mine.join("main.js"), text).expect("main.js");
        (std::fs::File::options()
            .write(true)
            .open(mine.join("main.js")))
        .and_then(|file| file.set_modified(modified))
        .expect("modified");
    };
    write(BROKEN, ago(100));
    let manifest = r#"{ "api": "1.2", "title": "Mine", "cloned_from": "sidebar" }"#;
    std::fs::write(mine.join("mod.json"), manifest).expect("manifest");
    let block = ModCopy::of_layout(
        &Layout::parse(
            r#"{ "type": "row", "children": [
                { "id": "sidebar", "type": "block", "size": { "px": 256 }, "content": { "mod": "mine" } },
                { "id": "canvas", "type": "block", "content": "canvas" } ] }"#,
        )
        .expect("layout"),
    );
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    let mut set = ModSet::new(mods.clone(), Hosting::new(Rc::new(Quiet)));
    vcx.update(|window, cx| set.sync(&block, window, cx));
    assert_eq!(set.stand_ins().len(), 1, "the stand-in shows");

    // An overlay by the block's id, of the same mod, starts afresh with no
    // stand-in; the block, named again, gets its stand-in back.
    let overlay = [ModCopy {
        id: "sidebar".to_owned(),
        name: "mine".to_owned(),
        props: Value::Null,
        stand_in: None,
    }];
    set.restart("sidebar");
    vcx.update(|window, cx| set.sync(&overlay, window, cx));
    assert_eq!(set.stand_ins(), [], "the overlay has no stand-in");
    vcx.update(|window, cx| set.sync(&block, window, cx));
    vcx.update(|_, cx| assert!(matches!(set.placed("sidebar", cx), Some(Placed::View(_)))));
    assert_eq!(set.stand_ins().len(), 1, "the block's stand-in is back");

    // An older `main.js` put back, `mod.json` still the newest file.
    std::thread::sleep(specular_mods::SOURCE_POLL);
    write(FIXED, ago(200));
    assert!(vcx.update(|window, cx| set.sync(&block, window, cx)));
    draw_then_sync(&mut set, &block, "sidebar", &mut vcx);
    assert_eq!(set.stand_ins(), [], "the fixed mod swaps in");

    // A save the watcher saw right after a look is looked at by the next
    // sync, not lost to the wait between looks.
    vcx.update(|window, cx| set.sync(&block, window, cx));
    write(&FIXED.replace("dock", "dock again"), ago(0));
    set.source_changed();
    assert!(
        vcx.update(|window, cx| set.sync(&block, window, cx)),
        "the save loads"
    );

    // An edit that keeps the file's size and time.
    let at = ago(300);
    write(FIXED, at);
    set.source_changed();
    vcx.update(|window, cx| set.sync(&block, window, cx));
    let folder = specular_mods::source_stamp(&mods);
    write(&FIXED.replace("dock", "kcod"), at);
    assert_ne!(
        specular_mods::source_stamp(&mods),
        folder,
        "the watcher sees it"
    );
    set.source_changed();
    assert!(
        vcx.update(|window, cx| set.sync(&block, window, cx)),
        "the same-size edit loads"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// The stand-in is handed the shipped layout's props, not the broken
/// mod's, and a mod takes its block from the stand-in only once its first
/// render builds: one that throws as it renders shows the stand-in, with
/// why in its `.error`, the notice kept.
#[gpui::test]
fn the_stand_in_stays_until_the_mod_draws(cx: &mut TestAppContext) {
    cx.update(gpui_shell::init);
    let home = std::env::temp_dir().join(format!("specular-set-draws-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mods = home.join("mods");
    shipped::install(&mods).expect("installed");
    let sidebar_of = |name: &str| {
        ModCopy::of_layout(
            &Layout::parse(&format!(
                r#"{{ "type": "row", "children": [
                {{ "id": "sidebar", "type": "block", "size": {{ "px": 256 }},
                   "content": {{ "mod": "{name}", "props": {{ "hidden": 5 }} }} }},
                {{ "id": "canvas", "type": "block", "content": "canvas" }} ] }}"#
            ))
            .expect("layout"),
        )
    };
    let own = |name: &str, script: &str| {
        let dir = mods.join(name);
        std::fs::create_dir_all(&dir).expect("mod");
        let manifest = r#"{ "api": "1.2", "title": "Mine", "cloned_from": "sidebar" }"#;
        std::fs::write(dir.join("mod.json"), manifest).expect("manifest");
        std::fs::write(dir.join("main.js"), script).expect("main.js");
        shipped::error_file(&dir)
    };
    let why = |error_file: &Path| std::fs::read_to_string(error_file).unwrap_or_default();
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    let mut set = ModSet::new(mods.clone(), Hosting::new(Rc::new(Quiet)));

    // A mod that does not load: the stand-in, handed its own props, draws.
    let error_file = own("mine", BROKEN);
    let copies = sidebar_of("mine");
    vcx.update(|window, cx| set.sync(&copies, window, cx));
    draw_then_sync(&mut set, &copies, "sidebar", &mut vcx);
    assert_eq!(
        set.hosting()
            .revisions
            .borrow()
            .get("mods/sidebar.stand-in/props"),
        Some(&json!({ "material": "sidebar" })),
        "the shipped layout's props for the sidebar"
    );
    vcx.update(|_, cx| {
        let stand_in = set
            .loaded()
            .find(|loaded| loaded.id() == "sidebar.stand-in");
        let rendered = stand_in.and_then(|stand_in| stand_in.first_render(cx));
        assert_eq!(rendered, Some(Ok(())), "the stand-in draws");
    });

    // A save that loads but throws as it renders: the stand-in stays.
    own("mine", THROWS);
    set.source_changed();
    vcx.update(|window, cx| set.sync(&copies, window, cx));
    assert_eq!(set.stand_ins().len(), 1, "kept while on trial");
    assert!(
        why(&error_file).contains("loading mod"),
        "{}",
        why(&error_file)
    );
    draw_then_sync(&mut set, &copies, "sidebar", &mut vcx);
    assert_eq!(set.stand_ins().len(), 1, "back to the stand-in");
    assert!(why(&error_file).contains("no rows"), "{}", why(&error_file));
    vcx.update(|_, cx| assert!(matches!(set.placed("sidebar", cx), Some(Placed::View(_)))));

    // A save that draws takes the block, and the notice and `.error` go.
    own("mine", FIXED);
    set.source_changed();
    vcx.update(|window, cx| set.sync(&copies, window, cx));
    assert_eq!(set.stand_ins().len(), 1, "kept until it draws");
    assert!(error_file.is_file());
    draw_then_sync(&mut set, &copies, "sidebar", &mut vcx);
    assert_eq!(set.stand_ins(), [], "the mod took its block");
    assert!(!error_file.exists(), "mine.error is taken away");

    // A mod that throws on its very first render gets the stand-in too.
    let error_file = own("thrower", THROWS);
    let copies = sidebar_of("thrower");
    vcx.update(|window, cx| set.sync(&copies, window, cx));
    draw_then_sync(&mut set, &copies, "sidebar", &mut vcx);
    assert_eq!(set.stand_ins().len(), 1, "{:?}", set.stand_ins());
    assert!(why(&error_file).contains("no rows"), "{}", why(&error_file));
    let _ = std::fs::remove_dir_all(&home);
}

/// A sidebar that throws on its first render because of its props, the
/// shipped sidebar handed `hidden: 5`, draws once the layout hands it good
/// ones, its source unchanged. A trial shown in its block, with no stand-in
/// yet, says it has rendered once a frame has drawn it, so the window
/// knows to bring the set in step again.
#[gpui::test]
fn a_sidebar_failed_by_its_props_draws_once_they_are_fixed(cx: &mut TestAppContext) {
    cx.update(gpui_shell::init);
    let home = std::env::temp_dir().join(format!("specular-set-props-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mods = home.join("mods");
    shipped::install(&mods).expect("installed");
    let hidden = |hidden: &str| {
        ModCopy::of_layout(
            &Layout::parse(&format!(
                r#"{{ "type": "row", "children": [
                {{ "id": "sidebar", "type": "block", "size": {{ "px": 256 }},
                   "content": {{ "mod": "sidebar", "props": {{ "hidden": {hidden} }} }} }},
                {{ "id": "canvas", "type": "block", "content": "canvas" }} ] }}"#
            ))
            .expect("layout"),
        )
    };
    let error_file = shipped::error_file(&mods.join("sidebar"));
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut vcx = VisualTestContext::from_window(*window, cx);
    let mut set = ModSet::new(mods.clone(), Hosting::new(Rc::new(Quiet)));

    let broken = hidden("5");
    vcx.update(|window, cx| set.sync(&broken, window, cx));
    let trials = vcx.update(|_, cx| set.on_trial(cx)).expect("on trial");
    vcx.update(|_, cx| assert!(!trials.rendered(cx), "not drawn yet"));
    draw(&set, "sidebar", &mut vcx);
    vcx.update(|_, cx| assert!(trials.rendered(cx), "drawn: a sync settles it"));
    vcx.update(|window, cx| set.sync(&broken, window, cx));
    assert_eq!(set.stand_ins().len(), 1, "it threw: the stand-in");
    let why = std::fs::read_to_string(&error_file).expect("sidebar.error");
    assert!(why.contains("rendering mod `sidebar`"), "{why}");
    assert!(vcx.update(|_, cx| set.on_trial(cx)).is_none());

    let fixed = hidden("[]");
    vcx.update(|window, cx| set.sync(&fixed, window, cx));
    assert!(
        vcx.update(|_, cx| set.on_trial(cx)).is_some(),
        "the new props load it on trial"
    );
    draw_then_sync(&mut set, &fixed, "sidebar", &mut vcx);
    assert_eq!(set.stand_ins(), [], "it draws with the props fixed");
    assert!(!error_file.exists(), "sidebar.error is taken away");
    let _ = std::fs::remove_dir_all(&home);
}
