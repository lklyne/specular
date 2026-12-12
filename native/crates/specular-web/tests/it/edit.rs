//! What each link may do, and an edit link editing the live canvas with the
//! desktop through a room (ADR 0065).

use glam::Vec2;
use specular_core::Modifiers;
use specular_doc::{Document, Rect};
use specular_interact::{Action, Effect, Event, ShareEvent};
use specular_sync::CanvasSync;
use specular_testkit::TestApp;
use specular_web::{Access, Mode, Policy, Viewer};

use crate::support::{NONE, canvas, click, drag, key, rect_of, screen, type_text, viewer_of};

pub(crate) const CMD: Modifiers = Modifiers { meta: true, ..NONE };

/// The live room: it merges what each peer sends and relays it to the
/// others (server/src/live-room.ts).
pub(crate) struct Room {
    sync: CanvasSync,
    pub(crate) document: Document,
}

impl Room {
    #[track_caller]
    fn take(&mut self, update: &[u8]) {
        if let Err(error) = self.sync.apply_remote(update, &mut self.document) {
            panic!("the room refused an update: {error}");
        }
    }
}

/// The desktop sharing the published canvas, its room, and a viewer.
pub(crate) struct Live {
    pub(crate) room: Room,
    pub(crate) desktop: TestApp,
    pub(crate) viewer: Viewer,
    /// What the desktop asked its shell for besides sending to the room,
    /// since a test last took it.
    pub(crate) desktop_effects: Vec<Effect>,
}

/// The desktop shares the canvas the viewer was published with; the viewer
/// connects to its room when `connect`.
pub(crate) fn live(access: Access, connect: bool) -> Live {
    live_on(&canvas(), access, connect)
}

/// As [`live`], on the published canvas `published`.
pub(crate) fn live_on(published: &str, access: Access, connect: bool) -> Live {
    live_from(TestApp::from_canvas(published), published, access, connect)
}

/// As [`live_on`], with `desktop` showing the published canvas.
pub(crate) fn live_from(
    mut desktop: TestApp,
    published: &str,
    access: Access,
    connect: bool,
) -> Live {
    desktop.send(Event::Share(ShareEvent::Start));
    let state = sent(&mut desktop).remove(0);
    let (sync, document) = match CanvasSync::join(&state) {
        Ok(joined) => joined,
        Err(error) => panic!("{error}"),
    };
    let mut live = Live {
        room: Room { sync, document },
        desktop,
        viewer: viewer_of(published, access),
        desktop_effects: Vec::new(),
    };
    if connect {
        live.connect();
    }
    live
}

impl Live {
    /// The viewer's socket opens: the room sends its whole state first.
    pub(crate) fn connect(&mut self) {
        let state = self.room.sync.encode_state();
        self.viewer.live_state(state);
    }

    /// What the desktop sent reaches the room and nobody else, as while
    /// the viewer's socket is closed.
    fn desktop_to_room(&mut self) {
        for update in self.desktop_sent() {
            self.room.take(&update);
        }
    }

    /// Relays through the room until neither side has more to send.
    pub(crate) fn shuttle(&mut self) {
        for round in 0.. {
            assert!(round < 8, "the peers kept sending");
            let from_desktop = self.desktop_sent();
            let from_viewer = self.viewer.take_live_updates();
            if from_desktop.is_empty() && from_viewer.is_empty() {
                return;
            }
            for update in from_desktop {
                self.room.take(&update);
                self.viewer.live_update(update);
            }
            for update in from_viewer {
                self.room.take(&update);
                let canvas = self.desktop.app().space().active().id.clone();
                let event = ShareEvent::Receive { canvas, update };
                self.desktop.send(Event::Share(event));
            }
        }
    }

    /// What the desktop sent to the room; the rest of its effects are
    /// kept in `desktop_effects`.
    fn desktop_sent(&mut self) -> Vec<Vec<u8>> {
        let mut updates = Vec::new();
        for effect in self.desktop.take_effects() {
            match effect {
                Effect::ShareSend { update, .. } => updates.push(update),
                other => self.desktop_effects.push(other),
            }
        }
        updates
    }

    #[track_caller]
    pub(crate) fn assert_converged(&self) {
        let viewer = self.viewer.app().document();
        for (name, other) in [
            ("desktop", self.desktop.document()),
            ("room", &self.room.document),
        ] {
            assert!(same(viewer, other), "the viewer and the {name} differ");
        }
    }
}

fn sent(app: &mut TestApp) -> Vec<Vec<u8>> {
    (app.take_effects().into_iter())
        .filter_map(|effect| match effect {
            Effect::ShareSend { update, .. } => Some(update),
            _ => None,
        })
        .collect()
}

/// The canvas two documents hold, leaving out view state.
pub(crate) fn same(a: &Document, b: &Document) -> bool {
    a.entities().eq(b.entities())
        && a.edges().eq(b.edges())
        && a.order() == b.order()
        && a.annotations() == b.annotations()
}

fn sticky_text(document: &Document) -> String {
    match document.entity(&"s1".into()).map(|entity| &entity.kind) {
        Some(specular_doc::Kind::Text(text)) => text.text.clone(),
        other => panic!("s1 is a text: {other:?}"),
    }
}

const STICKY: Rect = Rect::new(700.0, 100.0, 200.0, 200.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CommentGoes {
    Nowhere,
    ToTheServer,
    ToTheRoom,
}

#[test]
fn what_each_link_may_do() {
    use CommentGoes::{Nowhere, ToTheRoom, ToTheServer};
    let rows = [
        ("view", Access::View, false, Policy::View, Nowhere),
        ("view, live", Access::View, true, Policy::View, Nowhere),
        (
            "comment",
            Access::Comment,
            false,
            Policy::Comment,
            ToTheServer,
        ),
        (
            "comment, live",
            Access::Comment,
            true,
            Policy::Comment,
            ToTheServer,
        ),
        (
            "edit, room not answered",
            Access::Edit,
            false,
            Policy::Comment,
            ToTheServer,
        ),
        ("edit, live", Access::Edit, true, Policy::Edit, ToTheRoom),
    ];
    for (link, access, connect, policy, comment) in rows {
        let mut live = live(access, connect);
        let start = live.viewer.app().document().clone();
        assert_eq!(live.viewer.policy(), policy, "{link}");
        let edits = policy == Policy::Edit;

        // Drag the sticky, then delete it: it is selected once dragged.
        let on_sticky = screen(&live.viewer, (800.0, 200.0));
        drag(
            &mut live.viewer,
            on_sticky,
            on_sticky + Vec2::new(100.0, 0.0),
        );
        let moved = rect_of(&live.viewer, "s1").is_some_and(|rect| rect != STICKY);
        assert_eq!(moved, edits, "{link}: the drag moves the sticky");
        key(&mut live.viewer, "Backspace", "Backspace", NONE);
        let deleted = rect_of(&live.viewer, "s1").is_none();
        assert_eq!(deleted, edits, "{link}: Backspace deletes it");

        let commenting = live.viewer.set_mode(Mode::Comment);
        assert_eq!(commenting, comment != Nowhere, "{link}: comment mode");
        if commenting {
            let empty = screen(&live.viewer, (600.0, 600.0));
            click(&mut live.viewer, empty);
            type_text(&mut live.viewer, "tighten");
            key(&mut live.viewer, "Enter", "Enter", NONE);
        }
        let to_server = live.viewer.take_new_comments().len();
        assert_eq!(
            to_server == 1,
            comment == ToTheServer,
            "{link}: to the server"
        );
        live.shuttle();
        let in_room = live.room.document.annotations().len();
        assert_eq!(in_room == 1, comment == ToTheRoom, "{link}: to the room");
        assert_eq!(
            live.desktop.document().entity(&"s1".into()).is_none(),
            edits,
            "{link}: the desktop sees the delete"
        );

        // Undo: an edit link takes back its own steps, the others nothing.
        for _ in 0..3 {
            key(&mut live.viewer, "KeyZ", "z", CMD);
        }
        live.shuttle();
        if edits {
            assert!(same(live.viewer.app().document(), &start), "{link}: undone");
            live.assert_converged();
        } else {
            assert_eq!(rect_of(&live.viewer, "s1"), Some(STICKY), "{link}");
        }
    }
}

#[test]
fn an_edit_link_and_the_desktop_converge() {
    let mut live = live(Access::Edit, true);

    // The browser draws a stroke and moves the sticky; at the same time
    // the desktop types into it.
    key(&mut live.viewer, "KeyM", "m", NONE);
    let from = screen(&live.viewer, (200.0, 600.0));
    drag(&mut live.viewer, from, from + Vec2::new(150.0, 40.0));
    key(&mut live.viewer, "KeyV", "v", NONE);
    let on_sticky = screen(&live.viewer, (800.0, 200.0));
    drag(
        &mut live.viewer,
        on_sticky,
        on_sticky + Vec2::new(0.0, 120.0),
    );
    live.desktop
        .double_click((800.0, 200.0))
        .type_text("!")
        .key(specular_interact::Key::Escape);
    live.shuttle();

    live.assert_converged();
    let document = live.desktop.document();
    assert_eq!(
        document.entities().count(),
        3,
        "the stroke reached the desktop"
    );
    assert_ne!(live.desktop.rect("s1"), STICKY, "so did the move");
    assert!(sticky_text(live.viewer.app().document()).ends_with('!'));

    // The browser's undo takes back its move, not the desktop's typing.
    key(&mut live.viewer, "KeyZ", "z", CMD);
    live.shuttle();
    live.assert_converged();
    assert_eq!(live.desktop.rect("s1"), STICKY);
    assert!(sticky_text(live.desktop.document()).ends_with('!'));
    assert_eq!(live.desktop.document().entities().count(), 3);
    key(&mut live.viewer, "KeyZ", "z", CMD);
    live.shuttle();
    assert!(
        !live.viewer.app().can_undo(),
        "the stroke was its last step"
    );
    assert_eq!(live.desktop.document().entities().count(), 2);

    live.desktop.assert_undo_returns_to_start();
    live.shuttle();
    live.assert_converged();
}

#[test]
fn edits_made_while_the_room_was_away_reach_it() {
    let mut live = live(Access::Edit, true);

    // The browser's move never arrives: the socket dropped under it.
    let on_sticky = screen(&live.viewer, (800.0, 200.0));
    drag(
        &mut live.viewer,
        on_sticky,
        on_sticky + Vec2::new(0.0, 150.0),
    );
    drop(live.viewer.take_live_updates());
    // Meanwhile the desktop deletes the page.
    live.desktop.select(&["p1"]).act(Action::Delete);
    live.desktop_to_room();

    live.connect();
    live.shuttle();
    live.assert_converged();
    assert_ne!(
        live.desktop.rect("s1"),
        STICKY,
        "the move reached the desktop"
    );
    assert!(live.viewer.app().document().entity(&"p1".into()).is_none());

    assert!(
        live.viewer.app().can_undo(),
        "reconnecting kept the browser's steps"
    );
    key(&mut live.viewer, "KeyZ", "z", CMD);
    live.shuttle();
    assert_eq!(live.desktop.rect("s1"), STICKY);
    live.desktop.assert_undo_returns_to_start();
    live.shuttle();
    live.assert_converged();
}

#[test]
fn a_revoked_edit_link_only_looks() {
    let mut live = live(Access::Edit, true);
    let start = live.viewer.app().document().clone();
    live.viewer.link_ended();
    assert_eq!(live.viewer.policy(), Policy::View);
    let on_sticky = screen(&live.viewer, (800.0, 200.0));
    drag(
        &mut live.viewer,
        on_sticky,
        on_sticky + Vec2::new(100.0, 0.0),
    );
    key(&mut live.viewer, "Backspace", "Backspace", NONE);
    assert!(
        same(live.viewer.app().document(), &start),
        "nothing changed"
    );
    assert!(live.viewer.take_live_updates().is_empty(), "nothing sent");
}
