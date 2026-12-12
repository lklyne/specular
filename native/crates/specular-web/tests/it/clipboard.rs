//! Copy, cut and paste for an edit link, in the app's own clipboard format
//! so they work between the browser and the desktop, and the tool defaults
//! a browser keeps (ADR 0065).

use specular_core::{PointerButton, PointerEventKind};
use specular_interact::{Action, ClipboardContent, Effect, Event, ToolDefaults};
use specular_web::{Access, Viewer};

use crate::edit::{CMD, live, same};
use crate::support::{NONE, canvas, click, key, screen, viewer_of};

fn entities(viewer: &Viewer) -> usize {
    viewer.app().document().entities().count()
}

/// The one text copied since the last look.
#[track_caller]
fn copied(viewer: &mut Viewer) -> String {
    let mut writes = viewer.take_clipboard_writes();
    assert_eq!(writes.len(), 1, "one copy");
    writes.remove(0)
}

#[test]
fn copy_cut_and_paste_go_through_the_room_and_the_desktop() {
    let mut live = live(Access::Edit, true);
    let start = live.viewer.app().document().clone();

    // Copy the sticky and paste it in the browser.
    let on_sticky = screen(&live.viewer, (800.0, 200.0));
    click(&mut live.viewer, on_sticky);
    key(&mut live.viewer, "KeyC", "c", CMD);
    let text = copied(&mut live.viewer);
    assert!(text.starts_with("specular:canvas:"), "the app's format");
    let empty = screen(&live.viewer, (300.0, 600.0));
    click(&mut live.viewer, empty);
    live.viewer.paste_text(text.clone());
    assert_eq!(entities(&live.viewer), 3, "the paste");
    live.shuttle();
    live.assert_converged();

    // Cut the copy: it leaves, and is on the clipboard.
    key(&mut live.viewer, "KeyX", "x", CMD);
    assert!(copied(&mut live.viewer).starts_with("specular:canvas:"));
    assert_eq!(entities(&live.viewer), 2, "the cut");
    live.shuttle();
    live.assert_converged();
    key(&mut live.viewer, "KeyZ", "z", CMD);
    assert_eq!(entities(&live.viewer), 3, "undo puts the cut back");
    live.shuttle();
    live.assert_converged();

    // The browser's copy pastes on the desktop, and the desktop's in the
    // browser.
    live.desktop.send(Event::Clipboard(ClipboardContent {
        text: Some(text),
        image: None,
    }));
    live.shuttle();
    live.desktop.select(&["s1"]).act(Action::Copy);
    let from_desktop = (live.desktop.take_effects().into_iter()).find_map(|effect| match effect {
        Effect::WriteClipboard(text) => Some(text),
        _ => None,
    });
    let Some(from_desktop) = from_desktop else {
        panic!("the desktop copied nothing");
    };
    live.viewer.paste_text(from_desktop);
    live.shuttle();
    live.assert_converged();
    assert_eq!(entities(&live.viewer), 5, "both pastes");

    // The browser's undo takes back its own steps, the desktop's its own.
    for _ in 0..3 {
        key(&mut live.viewer, "KeyZ", "z", CMD);
    }
    live.desktop.act(Action::Undo);
    live.shuttle();
    live.assert_converged();
    assert!(same(live.viewer.app().document(), &start), "back to start");
    live.desktop.assert_undo_returns_to_start();
}

#[test]
fn only_an_edit_link_on_the_live_canvas_copies_and_pastes() {
    let clipboard = {
        let mut live = live(Access::Edit, true);
        live.viewer
            .run_command("edit.select-all", &serde_json::Value::Null);
        key(&mut live.viewer, "KeyC", "c", CMD);
        copied(&mut live.viewer)
    };
    let rows = [
        ("view", Access::View, true),
        ("comment", Access::Comment, true),
        ("edit, room not answered", Access::Edit, false),
    ];
    for (link, access, connect) in rows {
        let mut live = live(access, connect);
        live.viewer.set_clipboard_readable(true);
        let start = live.viewer.app().document().clone();
        let on_sticky = screen(&live.viewer, (800.0, 200.0));
        click(&mut live.viewer, on_sticky);
        key(&mut live.viewer, "KeyA", "a", CMD);
        key(&mut live.viewer, "KeyC", "c", CMD);
        key(&mut live.viewer, "KeyX", "x", CMD);
        assert!(!live.viewer.press("menu.copy"), "{link}");
        live.viewer.paste_text(clipboard.clone());
        assert!(
            live.viewer.take_clipboard_writes().is_empty(),
            "{link}: nothing written"
        );
        assert!(!live.viewer.take_clipboard_read(), "{link}: nothing read");
        assert!(
            same(live.viewer.app().document(), &start),
            "{link}: nothing pasted or cut"
        );
    }
}

#[test]
fn the_menu_pastes_only_where_the_page_can_read_the_clipboard() {
    let mut live = live(Access::Edit, true);
    let menu_paste = |viewer: &mut Viewer| {
        let at = screen(viewer, (300.0, 600.0));
        let button = PointerButton::Right;
        for kind in [
            PointerEventKind::Down {
                button,
                click_count: 1,
            },
            PointerEventKind::Up {
                button,
                click_count: 1,
            },
        ] {
            viewer.pointer(kind, at, NONE);
        }
        let pressed = viewer.press("menu.paste");
        viewer.menu_closed();
        pressed
    };
    assert!(!menu_paste(&mut live.viewer), "greyed out");
    assert!(!live.viewer.take_clipboard_read());
    live.viewer.set_clipboard_readable(true);
    assert!(menu_paste(&mut live.viewer));
    assert!(live.viewer.take_clipboard_read(), "the page is asked");
}

#[test]
fn a_browser_keeps_its_tool_defaults() {
    let mut live = live(Access::Edit, true);
    assert!(live.viewer.press("tool.sticky"));
    let options = &live.viewer.chrome_model()["tool_options"];
    let swatch = options.to_string();
    let Some(id) = swatch
        .split('"')
        .find(|id| id.starts_with("sticky.color.") && *id != "sticky.color.0")
        .map(str::to_owned)
    else {
        panic!("no sticky colour in {options}");
    };
    assert!(live.viewer.press(&id), "{id}");
    let Some(kept) = live.viewer.take_tool_defaults() else {
        panic!("the change was not kept");
    };
    let changed = live.viewer.app().tool_defaults().clone();
    assert_ne!(changed, ToolDefaults::default());

    // The next visit in this browser starts with them.
    let mut next = viewer_of(&canvas(), Access::Edit);
    next.set_tool_defaults(&kept);
    assert_eq!(*next.app().tool_defaults(), changed);
}
