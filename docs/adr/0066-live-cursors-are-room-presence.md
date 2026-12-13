# ADR 0066: Live cursors are presence the room passes on and never keeps

**Status:** Proposed. Built in `server/`, `native/crates/specular-interact`, `specular-scene`, `specular-shell`, `specular-web` and `web/`; run in tests, in two browsers against a local `wrangler dev`, and desktop to desktop through the same room (`share/through_a_room.rs`). The user has not reviewed this ADR.
**Date:** 2026-12-12
**Amends:** [ADR 0050](./0050-live-rooms-for-shared-canvases.md), whose room carried only yrs updates.
**Related:** [ADR 0065](./0065-edit-links-edit-in-the-browser.md), the browser editing the live canvas. [ADR 0029](./0029-presence-acts-anchored-to-truth.md), the agent cursors these sit beside.
**Code:** `server/src/presence.ts`, `server/src/live-room.ts` (`PRESENCE`), tests in `server/test/live.test.ts`; `native/crates/specular-interact/src/peers.rs`, tests in `tests/it/peers.rs`; `native/crates/specular-scene/src/view/peers.rs`; `native/crates/specular-shell/src/share/{mod,socket}.rs`, `src/app/share_run.rs`; `native/crates/specular-web/src/viewer/live.rs`, tests in `tests/it/presence.rs`; `web/presence.js`.

## Context

A shared canvas showed what others changed but not where they were. People editing the same canvas reach for the same sticky, and someone viewing has no way to point at what they mean.

## Decision

**Presence is a third frame of the room, passed on and never stored.** `PRESENCE` (tag 2) carries JSON. A peer sends `{"name", "at": [x, y] | null}`, `at` in canvas space, null once its pointer has left the canvas. The room passes on `{"peer", "name", "at"}` to every other socket, with an id it gave the socket on connect, so nobody can speak for another peer, and `{"peer", "gone": true}` when a socket closes or its link is revoked. Nothing goes into the room's SQLite storage, the yrs document, undo or the `.canvas`. The room keeps each socket's last pointer in the socket's attachment (which survives the room hibernating) and sends a new socket every pointer on the canvas just after `STATE`.

**Every link may send presence.** A view or comment link sees the same live canvas and is as much a person in the room as an edit link; pointing is how a viewer says "this one". Presence changes nothing anyone keeps, so the reason for `CANNOT_EDIT` does not apply. A name is whatever the peer says, as comment author names already are.

**The room bounds it.** A payload over 512 bytes, malformed JSON, a missing name or a non-finite point is dropped, not answered with a close. A name is cut to 40 characters, and clients cut theirs before sending (`PeerPointer::to_json`), so the cap is sized for the longest name a client sends: 40 characters JSON escapes to six bytes each, plus two coordinates. Each socket has a bucket of 10 frames refilled at 25 a second; a frame with none left is dropped. A client sends at most 20 a second, so the bucket only bites on a client that ignores that.

**What to send is worked out in `update`, once for both shells.** After every event `peers::settle` compares the pointer on the active shared canvas, in canvas space, with what it last sent, and emits `Effect::SharePointer`: at most one each 50 ms (the newest position goes once the gap has passed), at once when the pointer leaves, and again every 10 s while it rests. A canvas that stops being shared, or is left for another, is told the pointer is gone. Peers not heard from for 30 s are dropped on the clock, and a dropped socket (`ShareEvent::Dropped`) forgets the room's peers until the room says who is there again. The desktop's socket thread sends only the newest presence frame waiting, and the browser's page holds only the newest while its socket is closed.

**Names.** The browser goes by the name a commenter gave (`specular.name` in local storage), or `Anonymous <animal>` picked for the page, and takes a name given later at once (`ShareEvent::Named`). The desktop goes by Owner on a canvas it published and Guest on one it joined, as the comment list names them.

**Drawn like the agent cursors.** `App::peer_cursors` lists the peers on the canvas shown; the scene draws each as the agent cursors' arrow in its colour with the name on a chip, at a fixed pixel size, under the agent cursors. The colour is picked from eight by a hash of the peer id, so every screen shows a person in the same one.

## Consequences

- A peer cursor is the pointer only: no selection, no viewport, no follow. Each would be another field in the same frame.
- Unlike agent and synced cursors there is no setting to hide peer cursors yet.
- A peer's cursor stays where it last was for up to 30 s after its socket dies without a close; the room's `gone` covers every close the runtime sees.
- The desktop needs no new transport and the deployed worker no new binding; an old client ignores tag 2, and a socket opened before this change has no presence state and sends none.
