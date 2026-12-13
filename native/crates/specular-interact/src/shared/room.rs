//! A shared canvas and its live room: connecting, starting, joining and
//! taking in a peer's update.

use std::collections::HashSet;

use specular_sync::CanvasSync;

use super::Shared;
use crate::space::{CanvasId, Parked};
use crate::update::{drop_dangling, open_document};
use crate::{ApiOutcome, App, Effect, edit, pages};

/// Starts connecting the active canvas, or a new one with `fresh`, to the
/// live room `link` opens.
pub(crate) fn connect(
    app: &mut App,
    link: String,
    fresh: bool,
    effects: &mut Vec<Effect>,
) -> ApiOutcome {
    if fresh {
        if let Err(reason) = crate::space::create(
            app,
            &app.space.active().project.clone(),
            None,
            true,
            effects,
        ) {
            return ApiOutcome::Refused(reason);
        }
    } else if app.history.is_shared() {
        return ApiOutcome::Refused("this canvas is shared already".to_owned());
    }
    let canvas = app.space.active().id.clone();
    let status = crate::share_button::Status::Joined(link.clone());
    app.shares.set(canvas.clone(), status);
    effects.push(Effect::ShareConnect { canvas, link });
    ApiOutcome::Done
}

pub(super) fn connected(app: &mut App, canvas: &CanvasId, state: &[u8], effects: &mut Vec<Effect>) {
    let shared = if *canvas == app.space.active().id {
        app.history.shared.clone()
    } else {
        let parked = app.space.parked_mut(canvas);
        parked.and_then(|parked| parked.history.shared.clone())
    };
    if let Some(shared) = shared {
        // Back after a drop: take what the room has, and send it everything
        // this canvas holds, which may include edits it never got.
        receive(app, canvas, state, effects);
        let update = shared.lock().encode_state();
        effects.push(Effect::ShareSend {
            canvas: canvas.clone(),
            update,
        });
        return;
    }
    if *canvas != app.space.active().id {
        tracing::warn!("a share connected after its canvas was left; it is closed");
        effects.push(Effect::ShareDisconnect(canvas.clone()));
        return;
    }
    if state.is_empty() {
        start(app, effects);
    } else {
        join(app, state, effects);
    }
}

/// The steps made before sharing were made against no shared document, so
/// they cannot be undone through one and are forgotten.
pub(super) fn start(app: &mut App, effects: &mut Vec<Effect>) {
    if app.history.is_shared() {
        return;
    }
    edit::note_shared::hold_read(app);
    let shareable = crate::guest_comments::shareable(app);
    let mut sync = match app.share_client {
        Some(client) => CanvasSync::new_as(&shareable, client),
        None => CanvasSync::new(&shareable),
    };
    sync.set_guests(crate::guest_comments::ids(app), &mut app.document);
    let state = sync.encode_state();
    app.history.local.clear();
    app.history.shared = Some(Shared::new(sync));
    effects.push(Effect::ShareSend {
        canvas: app.space.active().id.clone(),
        update: state,
    });
}

pub(super) fn join(app: &mut App, state: &[u8], effects: &mut Vec<Effect>) {
    let joined = match app.share_client {
        Some(client) => CanvasSync::join_as(state, client),
        None => CanvasSync::join(state),
    };
    match joined {
        Ok((sync, document)) => {
            // Every file it shows was named by a peer, before any is read.
            let canvas = app.space.active().id.clone();
            crate::shared_assets::peer_named(&mut app.assets, &canvas, &HashSet::new(), &document);
            open_document(app, document, effects);
            app.history.shared = Some(Shared::new(sync));
            crate::notes::take_held(app, true);
            crate::guest_comments::reopen(app);
            effects.push(Effect::Save);
        }
        Err(error) => tracing::warn!("shared canvas not joined: {error}"),
    }
}

pub(super) fn receive(app: &mut App, canvas: &CanvasId, update: &[u8], effects: &mut Vec<Effect>) {
    if *canvas != app.space.active().id {
        let App { space, assets, .. } = app;
        let found = space.parked_mut(canvas).is_some_and(|parked| {
            let Parked {
                document, history, ..
            } = parked;
            let before = crate::shared_assets::named_files(document);
            let ran = history.receive(update, document);
            crate::shared_assets::peer_named(assets, canvas, &before, document);
            ran
        });
        if found {
            effects.push(Effect::WriteCanvas(canvas.clone()));
        }
        return;
    }
    // As an undo does, keep the page hosts, the notes and the selection in
    // step with what the peer changed. Unlike an undo it lands mid-drag
    // too: the drag's next frame writes over any field they share.
    // The edit's text goes in first, so the peer's change merges with it
    // and comes back into the edit as only the peer's.
    edit::note_shared::share_working_text(app, effects);
    let before = pages::snapshot(app);
    let notes_before = edit::note::held(app);
    let files_before = crate::shared_assets::named_files(&app.document);
    if !app.history.receive(update, &mut app.document) {
        return;
    }
    let canvas = canvas.clone();
    crate::shared_assets::peer_named(&mut app.assets, &canvas, &files_before, &app.document);
    edit::note_shared::take_peer_text(app);
    edit::note_shared::write_received(app, &notes_before, effects);
    drop_dangling(app, effects);
    pages::reconcile(&before, app, effects);
}
