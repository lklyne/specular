//! A shell that cannot host pages, the inspector, files or agents never
//! offers them: their tools are not in the toolbar and do not arm, a paste
//! or a duplicate leaves pages out, dropped files are refused, and a page's
//! dock keeps only what any item has.

use serde_json::json;
use specular_doc::{Kind, Rect};
use specular_interact::{
    Action, ClipboardContent, DroppedFile, Effect, Event, Key, ShellCaps, Tool, ToolbarSection,
    control_named, run_named, toolbar,
};
use specular_testkit::{TestApp, page, sticky};

fn tool_ids(app: &TestApp) -> Vec<String> {
    (toolbar(app.app()).sections.into_iter())
        .filter_map(|section| match section {
            ToolbarSection::Tools(tools) => Some(tools),
            ToolbarSection::Zoom(_) => None,
        })
        .flatten()
        .map(|button| button.id.as_str().to_owned())
        .collect()
}

fn pages(app: &TestApp) -> usize {
    (app.document().entities())
        .filter(|entity| matches!(entity.kind, Kind::Page(_)))
        .count()
}

fn paste(app: &mut TestApp, text: String) {
    app.send(Event::Clipboard(ClipboardContent {
        text: Some(text),
        image: None,
    }));
}

#[test]
fn a_shell_without_pages_files_or_inspect_never_offers_them() {
    let mut app = TestApp::with_entities([
        page("p1", Rect::new(100.0, 100.0, 400.0, 300.0)),
        sticky("s1", Rect::new(600.0, 100.0, 200.0, 200.0), "note"),
    ]);
    assert!(tool_ids(&app).contains(&"tool.page".to_owned()));
    app.send(Event::ShellCaps(ShellCaps::NONE));

    let tools = tool_ids(&app);
    for gone in ["tool.page", "tool.inspect", "tool.document"] {
        assert!(!tools.iter().any(|id| id == gone), "{gone} in {tools:?}");
    }
    assert!(tools.iter().any(|id| id == "tool.sticky"), "{tools:?}");
    assert!(run_named(app.app(), "tool.set", &json!({ "tool": "page" })).is_err());
    assert!(run_named(app.app(), "tool.set", &json!({ "tool": "sticky" })).is_ok());
    app.key(Key::Char('p'));
    app.act(Action::SetTool(Tool::Inspect));
    assert_eq!(app.session().tool, Tool::Select);

    app.select(&["p1"]);
    assert!(control_named(app.app(), "page.url").is_err());

    // A duplicate and a paste of a page and a sticky make only the sticky.
    app.select(&["p1", "s1"]);
    app.act(Action::Duplicate);
    app.take_effects();
    app.act(Action::Copy);
    let copied = app
        .take_effects()
        .into_iter()
        .find_map(|effect| match effect {
            Effect::WriteClipboard(text) => Some(text),
            _ => None,
        });
    let Some(copied) = copied else {
        panic!("nothing copied");
    };
    paste(&mut app, copied);
    // An address pasted is its text, not a page.
    paste(&mut app, "example.com".to_owned());
    assert_eq!(pages(&app), 1);
    assert_eq!(app.document().entities().count(), 5);

    let before = app.document().clone();
    app.send(Event::FilesDropped {
        files: vec![DroppedFile {
            path: "/tmp/shot.png".to_owned(),
            space_path: None,
            image_size: Some((100, 100)),
        }],
        screen: None,
    });
    assert_eq!(app.document(), &before);
    let copies = app
        .take_effects()
        .into_iter()
        .filter(|effect| matches!(effect, Effect::CopyAsset { .. } | Effect::WriteAsset { .. }));
    assert_eq!(copies.count(), 0);

    app.assert_undo_returns_to_start();
}
