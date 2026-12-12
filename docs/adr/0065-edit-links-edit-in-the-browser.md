# ADR 0065: Edit links edit in the browser

**Status:** Proposed. Built in `native/crates/specular-web`, `specular-interact`, `specular-sync` and `web/app.js`; run in tests and in a browser against a local room seeded by a stand-in for the desktop. The user has not reviewed this ADR.
**Date:** 2026-12-12
**Amends:** [ADR 0049](./0049-view-and-comment-web-client.md), where a web viewer could never edit, and [ADR 0050](./0050-live-rooms-for-shared-canvases.md), where the web viewer only followed the room.
**Related:** [ADR 0048](./0048-crdt-sync-as-a-yrs-mirror.md), the yrs mirror whose updates the browser now sends.
**Code:** `native/crates/specular-web/src/{access,viewer,viewer/edit,viewer/live,viewer/chrome,viewer/guests,keys,web,web/chrome}.rs`, tests in `native/crates/specular-web/tests/it/{edit,chrome}.rs`; `native/crates/specular-interact/src/guest_comments.rs`, `src/shared.rs`, `src/shell_caps.rs`; `native/crates/specular-sync/src/sync/guests.rs`; `web/app.js` (`sendLiveUpdates`, `sendGuestChanges`), `web/chrome.js`.

## Context

A share link has three scopes: view, comment and edit. The room already lets an edit socket send, and the desktop already edits through it. The web viewer opened with an edit link could still only comment, because ADR 0049 filtered its input and put back every change.

## Decision

**What input may do is a policy of the link and the room.** `Policy::of(access, live)`: view links look, comment links comment, and an edit link comments until the room has given it the canvas and edits from then on. The browser never shares into an empty room: the published version may be older than the desktop's canvas, and the desktop's first connection would race it.

**Editing is the app's own input.** On the live canvas an edit link's pointer events reach `update` as on the desktop, with the browser's click count, so double clicks edit text. The middle button still pans. Every key goes through the app's bindings, so undo, redo, delete and the tool keys work, with Control in place of Command off a Mac. The browser keeps reload, the address bar, tabs and windows, and for now copy, cut and paste. A right press opens the app's context menu. The put-back check is skipped.

**Edits go out through the room.** `Effect::ShareSend` becomes an update the page sends on the socket each frame, held while the socket is closed. On every connection an edit link sends `ShareEvent::Connected`: the first joins the room's canvas, and a later one merges the room's state and sends back the whole local state, so edits made while the room was away arrive. The document is never reopened while editing, since that clears undo.

**Undo is the browser's own.** A shared canvas's undo is the yrs `UndoManager` tracking local steps only, so Cmd+Z in the browser takes back the browser's steps and leaves the desktop's.

**Each viewer is its own yrs client.** `CanvasSync::new_as` and `join_as` take a client id, and the viewer passes the random seed the page already makes with `crypto.getRandomValues`. yrs's default is random on `wasm32-unknown-unknown` too (fastrand seeded through getrandom's `wasm_js` backend), so this makes the id explicit rather than fixing a collision.

**The palette is the app's own models.** The page draws the toolbar, the options of the tool in hand, the selection's dock and the context menu from `toolbar`, `tool_options`, `dock` and `context_menu`, as JSON from `Viewer::chrome` (sent only when it changed), with `web/chrome.js` copying the look of the desktop's toolbar, dock and menu mods. A control is pressed back by its name through `control.press`, a field's text through `field_action`, and a few commands run by name from an allow-list. The JSON is cut to what the link may do, and a press on a name it leaves out does nothing: a view link gets the select tool, a comment link (or an edit link before the room answers) the select and comment tools, whose presses switch what a press on the canvas does; only an edit link on the live canvas gets every tool, the options, the dock and the menu. The theme button, the zoom readout (the page has its own) and the menu's cut, copy and paste are left out. The viewer sends `Event::FloatingChrome`: the shell draws the chrome and its fields, but nothing it draws covers the viewport's edges, so the insets stay at zero; zoom to fit's 64 px margin clears the ribbon floating at the bottom and the dock floating at the top.

**The server's comments are guest comments.** `Event::GuestComments` puts the comments the server lists into the document with no undo step, in place of any of the canvas's own with the same id. `CanvasSync` holds their ids out in both directions: they are never written to the shared document, and a peer's change to the same id is not applied. Every link shows server comments this way. Comments an edit link makes on the live canvas are ordinary annotations and go through the room.

## Consequences

- Comments live in two stores. Comments made through the server's comment list (view and comment links, and edit links before the room answers) reach the desktop only when it pulls them. Comments made by an edit link on the live canvas are in the room. Resolving or deleting a guest comment goes through the server's comment routes: an edit link notes the change on the canvas (`Viewer::take_guest_changes`) and the page sends it as a `PATCH` or `DELETE`.
- Revoking or resetting an edit link closes its open sockets.
- What the browser cannot host is never offered. The viewer sends `Event::ShellCaps(ShellCaps::NONE)` (`specular-interact/src/shell_caps.rs`): the page, inspect and Document tools leave the toolbar and their keys and `tool.set` do nothing; a paste or a duplicate leaves out pages at an address (an HTML file's page is kept, since it shows a file the canvas already names); a pasted address becomes a sticky with its text; pasted images and dropped files are refused; a page's dock keeps only arranging and annotating, its context menu loses the page's history and lists; the agent panel and `chat.*` do nothing. The desktop's default is every capability on.
- The palette has no clipboard items and no Documents tool until the viewer has a clipboard and can write notes.
