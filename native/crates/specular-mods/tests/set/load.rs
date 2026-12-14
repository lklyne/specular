//! A copy loaded, failing with why, loaded again when its source or the
//! shipped mod it falls back to moves, and a theme's own mod.

use std::rc::Rc;

use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use specular_interact::{Layout, Overlay, RegionNode};
use specular_mods::{Hosting, ModCopy, ModSet, Placed, shipped};

use crate::{BROKEN, FIXED, Quiet, draw_then_sync};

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

/// The fingerprint of the mods' source: a file moved into its parent
/// folder moves it though the names and bytes it reads are the same, and
/// a pipe with a script's name, or a link to one, is never opened, so a
/// look does not wait on it.
#[test]
fn the_source_stamp_sees_folders_and_opens_only_regular_files() {
    let home = std::env::temp_dir().join(format!("specular-stamp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mods = home.join("mods");
    let mine = mods.join("mine");
    std::fs::create_dir_all(mine.join("a")).expect("mine/a");
    std::fs::write(mine.join("a/x.js"), FIXED).expect("a/x.js");
    let nested = specular_mods::source_stamp(&mods);
    std::fs::rename(mine.join("a/x.js"), mine.join("x.js")).expect("moved");
    assert_ne!(
        specular_mods::source_stamp(&mods),
        nested,
        "a/x.js moved to x.js, a/ left empty"
    );

    let pipe = home.join("pipe");
    let path = std::ffi::CString::new(pipe.to_string_lossy().as_bytes()).expect("a path");
    // SAFETY: `path` is a NUL-terminated string that outlives the call.
    assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0, "a pipe");
    std::os::unix::fs::symlink(&pipe, mine.join("linked.js")).expect("a link");
    let here = mine.join("pipe.js");
    let path = std::ffi::CString::new(here.to_string_lossy().as_bytes()).expect("a path");
    // SAFETY: as above.
    assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0, "a pipe");
    let (sent, looked) = std::sync::mpsc::channel();
    let folder = mods.clone();
    std::thread::spawn(move || {
        let _ = sent.send(specular_mods::source_stamp(&folder));
    });
    assert!(
        looked
            .recv_timeout(std::time::Duration::from_secs(5))
            .is_ok(),
        "the look did not wait on a pipe"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// Why a mod failed is written into a `.error` made new for it: a link
/// left at that name is replaced, and what it led to is left alone.
#[test]
fn an_error_file_is_written_without_following_a_link() {
    let home = std::env::temp_dir().join(format!("specular-error-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mine = home.join("mods/mine");
    std::fs::create_dir_all(&mine).expect("mine");
    let outside = home.join("outside.txt");
    std::fs::write(&outside, "someone else's").expect("outside");
    let error_file = shipped::error_file(&mine);
    std::os::unix::fs::symlink(&outside, &error_file).expect("a link");
    shipped::write_error(&mine, "it threw").expect("written");
    assert_eq!(
        std::fs::read_to_string(&outside).expect("outside"),
        "someone else's"
    );
    let meta = std::fs::symlink_metadata(&error_file).expect("mine.error");
    assert!(meta.is_file(), "a file of its own, not the link");
    assert_eq!(
        std::fs::read_to_string(&error_file).expect("mine.error"),
        "it threw\n"
    );
    let _ = std::fs::remove_dir_all(&home);
}
