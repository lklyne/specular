//! The shipped sidebar standing in for a sidebar block's mod that never
//! loaded and drew, until that mod loads and draws.

use std::path::Path;
use std::rc::Rc;

use gpui::{TestAppContext, VisualTestContext};
use serde_json::json;
use specular_interact::{Layout, Overlay, RegionNode};
use specular_mods::{Hosting, ModCopy, ModSet, Placed, shipped};

use crate::{BROKEN, FIXED, Quiet, THROWS, draw, draw_then_sync};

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

/// Does something to the stand-in's folder (the first path), given a
/// folder outside the mods folder (the second).
type Spoil = fn(&Path, &Path);

/// The stand-in is this build's own sidebar whatever is already in its
/// folder, `mods/.pristine/sidebar`: a manifest the loader would prefer, an
/// edit, an older build's files. Through a link it is not written at all,
/// and the block says why its mod failed instead.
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
/// ones, its source unchanged: whether the fix comes after a sync that
/// settled the throw, or on the very sync that settles it. A trial shown in
/// its block, with no stand-in yet, says it has rendered once a frame has
/// drawn it, so the window knows to bring the set in step again.
#[gpui::test]
fn a_sidebar_failed_by_its_props_draws_once_they_are_fixed(cx: &mut TestAppContext) {
    cx.update(gpui_shell::init);
    for settled_first in [true, false] {
        failed_by_props_then_fixed(settled_first, cx);
    }
}

#[expect(clippy::expect_used, reason = "a test fails by panicking")]
fn failed_by_props_then_fixed(settled_first: bool, cx: &mut TestAppContext) {
    let home = std::env::temp_dir().join(format!(
        "specular-set-props-{settled_first}-{}",
        std::process::id()
    ));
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
    if settled_first {
        vcx.update(|window, cx| set.sync(&broken, window, cx));
        assert_eq!(set.stand_ins().len(), 1, "it threw: the stand-in");
        assert!(vcx.update(|_, cx| set.on_trial(cx)).is_none());
    }

    let fixed = hidden("[]");
    vcx.update(|window, cx| set.sync(&fixed, window, cx));
    let why = std::fs::read_to_string(&error_file).expect("sidebar.error");
    assert!(why.contains("rendering mod `sidebar`"), "{why}");
    assert!(
        vcx.update(|_, cx| set.on_trial(cx)).is_some(),
        "the new props load it on trial"
    );
    draw_then_sync(&mut set, &fixed, "sidebar", &mut vcx);
    assert_eq!(set.stand_ins(), [], "it draws with the props fixed");
    assert!(!error_file.exists(), "sidebar.error is taken away");
    let _ = std::fs::remove_dir_all(&home);
}
