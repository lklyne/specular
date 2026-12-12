# ADR 0065: Edit links edit in the browser

**Status:** Proposed. Built in `native/crates/specular-web`, `specular-interact`, `specular-sync` and `web/app.js`; run in tests, not yet in a browser against a room. The user has not reviewed this ADR.
**Date:** 2026-12-12
**Amends:** [ADR 0049](./0049-view-and-comment-web-client.md), where a web viewer could never edit, and [ADR 0050](./0050-live-rooms-for-shared-canvases.md), where the web viewer only followed the room.
**Related:** [ADR 0048](./0048-crdt-sync-as-a-yrs-mirror.md), the yrs mirror whose updates the browser now sends.
**Code:** `native/crates/specular-web/src/{access,viewer,viewer/edit,viewer/live,keys,web}.rs`, tests in `native/crates/specular-web/tests/it/edit.rs`; `native/crates/specular-interact/src/guest_comments.rs`, `src/shared.rs`; `native/crates/specular-sync/src/sync/guests.rs`; `web/app.js` (`sendLiveUpdates`).

## Context

A share link has three scopes: view, comment and edit. The room already lets an edit socket send, and the desktop already edits through it. The web viewer opened with an edit link could still only comment, because ADR 0049 filtered its input and put back every change.

## Decision

**What input may do is a policy of the link and the room.** `Policy::of(access, live)`: view links look, comment links comment, and an edit link comments until the room has given it the canvas and edits from then on. The browser never shares into an empty room: the published version may be older than the desktop's canvas, and the desktop's first connection would race it.

**Editing is the app's own input.** On the live canvas an edit link's pointer events reach `update` as on the desktop, with the browser's click count, so double clicks edit text. The middle button still pans. Every key goes through the app's bindings, so undo, redo, delete and the tool keys work, with Control in place of Command off a Mac. The browser keeps reload, the address bar, tabs and windows, and for now copy, cut and paste. A right press does nothing until the page draws the context menu. The put-back check is skipped.

**Edits go out through the room.** `Effect::ShareSend` becomes an update the page sends on the socket each frame, held while the socket is closed. On every connection an edit link sends `ShareEvent::Connected`: the first joins the room's canvas, and a later one merges the room's state and sends back the whole local state, so edits made while the room was away arrive. The document is never reopened while editing, since that clears undo.

**Undo is the browser's own.** A shared canvas's undo is the yrs `UndoManager` tracking local steps only, so Cmd+Z in the browser takes back the browser's steps and leaves the desktop's.

**Each viewer is its own yrs client.** `CanvasSync::new_as` and `join_as` take a client id, and the viewer passes the random seed the page already makes with `crypto.getRandomValues`. yrs's default is random on `wasm32-unknown-unknown` too (fastrand seeded through getrandom's `wasm_js` backend), so this makes the id explicit rather than fixing a collision.

**The server's comments are guest comments.** `Event::GuestComments` puts the comments the server lists into the document with no undo step, in place of any of the canvas's own with the same id. `CanvasSync` holds their ids out in both directions: they are never written to the shared document, and a peer's change to the same id is not applied. Every link shows server comments this way. Comments an edit link makes on the live canvas are ordinary annotations and go through the room.

## Consequences

- Comments live in two stores. Comments made through the server's comment list (view and comment links, and edit links before the room answers) reach the desktop only when it pulls them. Comments made by an edit link on the live canvas are in the room. Resolving or deleting a guest comment still goes through the server's comment routes.
- A revoked or reset edit link keeps its open socket until it reconnects. The server has to close those sockets.
- Tools whose effects the browser cannot run (pages, inspect, files, agents) are still offered; their effects are dropped. Taking them out of the toolbar is the next slice.
- The web page has no toolbar, tool options, dock or context menu yet. An edit link edits through the pan and comment buttons and the keyboard.
