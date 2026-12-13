//! The files of a shared canvas (ADR 0065) as an untrusted peer names
//! them: the desktop never reads an owner's file into the room, never
//! writes over one it has not read, and asks about each file once.

#![expect(clippy::panic, reason = "a helper fails the test it is called from")]

use specular_doc::{Command, Document, Entity, FileRef, Kind, Rect};
use specular_interact::{
    Action, CanvasAction, CanvasId, Effect, Event, ImageNotice, NoteNotice, NoteState, ShareEvent,
};
use specular_sync::CanvasSync;
use specular_testkit::{TestApp, document, sticky};

fn shows(id: &str, file: &str) -> Entity {
    let file = FileRef {
        file: file.to_owned(),
        ..FileRef::default()
    };
    Entity::new(id, Rect::new(0.0, 400.0, 300.0, 200.0), Kind::File(file))
}

fn one_sticky() -> Document {
    document([sticky("s1", Rect::new(0.0, 0.0, 200.0, 100.0), "one")])
}

/// A peer of the shared canvas `app` just started, joined from its state.
struct Peer {
    sync: CanvasSync<()>,
    document: Document,
}

impl Peer {
    fn join(app: &mut TestApp) -> Self {
        let state = (app.take_effects().into_iter())
            .find_map(|effect| match effect {
                Effect::ShareSend { update, .. } => Some(update),
                _ => None,
            })
            .unwrap_or_else(|| panic!("sharing sends the canvas"));
        let (sync, document) = match CanvasSync::join(&state) {
            Ok(joined) => joined,
            Err(error) => panic!("{error}"),
        };
        Self { sync, document }
    }

    /// Runs `commands`, and the update they make reaches `app`'s `canvas`.
    fn send(&mut self, app: &mut TestApp, canvas: &CanvasId, commands: Vec<Command>) {
        for command in commands {
            if let Err(error) = self.sync.apply(&mut self.document, command) {
                panic!("{error}");
            }
        }
        if let Some(update) = self.sync.take_outgoing() {
            let canvas = canvas.clone();
            app.send(Event::Share(ShareEvent::Receive { canvas, update }));
        }
    }
}

fn insert(entity: Entity) -> Command {
    Command::InsertEntity {
        entity: Box::new(entity),
        at: 0,
    }
}

fn set_note(file: &str, text: &str) -> Command {
    Command::SetNote {
        file: file.to_owned(),
        text: Some(text.to_owned()),
    }
}

fn set_asset(file: &str, hash: &str) -> Command {
    Command::SetAsset {
        file: file.to_owned(),
        hash: Some(hash.to_owned()),
    }
}

fn active(app: &TestApp) -> CanvasId {
    app.app().space().active().id.clone()
}

fn read(app: &mut TestApp, file: &str, text: &str) {
    let notice = NoteNotice::Text(text.to_owned());
    let file = file.to_owned();
    app.send(Event::Note { file, notice });
}

fn writes(effects: &[Effect], file: &str) -> Vec<String> {
    (effects.iter())
        .filter_map(|effect| match effect {
            Effect::WriteNote { file: to, text } if to == file => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_document_a_peer_names_is_never_read_into_the_room() {
    let mut desktop = TestApp::from_document(one_sticky());
    desktop.send(Event::Share(ShareEvent::Start));
    let mut peer = Peer::join(&mut desktop);
    let named = [
        "README.md",
        "../out.md",
        "/etc/secret.md",
        "local-file:///etc/secret.md",
    ];
    let canvas = active(&desktop);
    let entities = (named.iter().enumerate())
        .map(|(n, file)| insert(shows(&format!("f{n}"), file)))
        .collect();
    peer.send(&mut desktop, &canvas, entities);
    let loads: Vec<String> = (desktop.take_effects().into_iter())
        .filter_map(|effect| match effect {
            Effect::LoadNote { file } => Some(file),
            _ => None,
        })
        .collect();
    assert_eq!(
        loads,
        ["README.md"],
        "a file outside the folder is not read"
    );
    for file in named {
        read(&mut desktop, file, "the owner's words");
        assert_eq!(
            desktop.document().note(file),
            None,
            "{file} reached the room"
        );
    }
    assert!(
        !desktop.app().can_undo(),
        "a peer's change is its own to undo"
    );
}

#[test]
fn a_peer_never_has_the_desktop_write_over_a_file_it_has_not_read() {
    let mut desktop = TestApp::from_document(one_sticky());
    desktop.send(Event::Share(ShareEvent::Start));
    let mut peer = Peer::join(&mut desktop);
    let canvas = active(&desktop);

    // A text for a file the canvas does not show is never written.
    peer.send(&mut desktop, &canvas, vec![set_note("README.md", "pwned")]);
    assert_eq!(writes(&desktop.take_effects(), "README.md"), [""; 0]);

    // Shown, the file may be made, never written over: the shell refuses
    // the write, and the folder's text stays.
    let commands = vec![
        insert(shows("f1", "README.md")),
        set_note("README.md", "pwned 2"),
    ];
    peer.send(&mut desktop, &canvas, commands);
    let effects = desktop.take_effects();
    assert_eq!(writes(&effects, "README.md"), ["pwned 2"]);
    let notice = NoteNotice::Refused {
        disk: "the owner's words".to_owned(),
        ours: "pwned 2".to_owned(),
    };
    let file = "README.md".to_owned();
    desktop.send(Event::Note { file, notice });
    let effects = desktop.take_effects();
    assert!(
        writes(&effects, "README.md")
            .iter()
            .all(|text| text != "pwned 2"),
        "{effects:?}"
    );
    let copied = (effects.iter()).any(|effect| {
        matches!(effect, Effect::WriteNote { file, text } if file != "README.md" && text == "pwned 2")
    });
    assert!(copied, "the peer's text goes to a copy: {effects:?}");
    let kept = Some(NoteState::Ready("the owner's words".into()));
    assert_eq!(desktop.app().note("README.md"), kept.as_ref());
    assert_ne!(
        desktop.document().note("README.md"),
        Some("the owner's words")
    );
}

#[test]
fn an_image_a_peer_names_on_a_canvas_out_of_view_is_never_uploaded() {
    let mut desktop = TestApp::with_space([("A", one_sticky()), ("B", one_sticky())]);
    desktop.send(Event::Share(ShareEvent::Start));
    let mut peer = Peer::join(&mut desktop);
    let shared = active(&desktop);
    let other = desktop.app().space().canvases()[1].id.clone();
    desktop.act(Action::Canvas(CanvasAction::Switch(other)));
    peer.send(
        &mut desktop,
        &shared,
        vec![insert(shows("f1", "private.png"))],
    );
    desktop.act(Action::Canvas(CanvasAction::Switch(shared)));
    let image = (desktop.take_effects().into_iter())
        .find_map(|effect| match effect {
            Effect::LoadImage { image, file } if file == "private.png" => Some(image),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the desktop shows the image"));
    let notice = ImageNotice::Ready {
        width: 4,
        height: 3,
    };
    desktop.send(Event::Image { image, notice });
    let uploads = (desktop.take_effects().into_iter())
        .filter(|effect| matches!(effect, Effect::ShareUploadAsset { .. }))
        .count();
    assert_eq!(uploads, 0, "a file a peer named is the peer's to upload");
}

#[test]
fn a_reconnect_asks_again_only_about_what_was_never_answered() {
    let mut desktop = TestApp::from_document(one_sticky());
    desktop.send(Event::Share(ShareEvent::Start));
    let mut peer = Peer::join(&mut desktop);
    let canvas = active(&desktop);
    let commands = vec![
        insert(shows("f1", "shot.png")),
        set_asset("shot.png", "aaa"),
        insert(shows("f2", "lost.png")),
        set_asset("lost.png", "ccc"),
    ];
    peer.send(&mut desktop, &canvas, commands);
    let fetches = |effects: Vec<Effect>| -> Vec<(String, String)> {
        (effects.into_iter())
            .filter_map(|effect| match effect {
                Effect::ShareFetchAsset { file, hash, .. } => Some((file, hash)),
                _ => None,
            })
            .collect()
    };
    let mut asked = fetches(desktop.take_effects());
    asked.sort();
    assert_eq!(
        asked,
        [
            ("lost.png".to_owned(), "ccc".to_owned()),
            ("shot.png".to_owned(), "aaa".to_owned())
        ]
    );
    // The folder holds other bytes for one; the other's answer is lost.
    let conflict = ShareEvent::AssetConflict {
        canvas: canvas.clone(),
        file: "shot.png".to_owned(),
        theirs: "aaa".to_owned(),
        ours: "bbb".to_owned(),
    };
    desktop.send(Event::Share(conflict));
    let [(copy, theirs)] = fetches(desktop.take_effects())
        .try_into()
        .unwrap_or_else(|asked| panic!("the peer's bytes go to one copy: {asked:?}"));
    let written = ShareEvent::AssetWritten {
        canvas: canvas.clone(),
        file: copy,
        hash: theirs,
    };
    desktop.send(Event::Share(written));
    desktop.take_effects();
    // The other desktop names its bytes again, and the room keeps them.
    peer.send(&mut desktop, &canvas, vec![set_asset("shot.png", "aaa")]);
    assert_eq!(fetches(desktop.take_effects()), []);

    let state = peer.sync.encode_state();
    desktop.send(Event::Share(ShareEvent::Connected { canvas, state }));
    assert_eq!(
        fetches(desktop.take_effects()),
        [("lost.png".to_owned(), "ccc".to_owned())],
        "a conflict is not copied again on every reconnect"
    );
}

#[test]
fn a_canvas_out_of_the_room_shows_its_file_as_read_last() {
    let note = || document([shows("n1", "plan.md")]);
    let mut desktop = TestApp::with_space([("A", note()), ("B", note())]);
    read(&mut desktop, "plan.md", "one");
    desktop.send(Event::Share(ShareEvent::Start));
    desktop.send(Event::Share(ShareEvent::Stop));
    let a = active(&desktop);
    let b = desktop.app().space().canvases()[1].id.clone();
    desktop.act(Action::Canvas(CanvasAction::Switch(b)));
    read(&mut desktop, "plan.md", "two");
    desktop.act(Action::Canvas(CanvasAction::Switch(a)));
    let read_last = Some(NoteState::Ready("two".into()));
    assert_eq!(desktop.app().note("plan.md"), read_last.as_ref());
}
