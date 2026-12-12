# ADR 0064: The CDP proxy holds an agent's input until its cursor arrives

**Status:** Accepted, built. Supersedes [ADR 0046](./0046-agent-browser-announces-its-acts.md).
**Date:** 2026-11-29
**Related:** [ADR 0029](./0029-presence-acts-anchored-to-truth.md), the rule this keeps: the cursor arrives before the page reacts. [ADR 0046](./0046-agent-browser-announces-its-acts.md), the patch this removes.

## Context

ADR 0046 patched agent-browser so it would say where it was about to act. The proxy could not work that out alone. The old agent-browser resolved its target in several ways, and the point it pressed was not the one it had measured when the page scrolled first.

agent-browser v0.44 and v0.45 changed that. Before a click, hover or tap, it now scrolls the target into view, waits for layout to settle and checks that the browser would deliver a press at that point to the target. Then it sends `Input.dispatchMouseEvent`, starting with a `mouseMoved` at the press point. That point is final and it passes through our `PageProxy`.

The patch also no longer applies. It was written against v0.38.1. Against v0.45.0, three of its five files fail: `actions.rs` tripled in size, `click` takes a `ClickSpec`, `resolve_element_center` takes a new argument, and `fill`, `type`, `check` and `select` moved to a new `forms.rs`. Bumping means rewriting it. The patch already costs us a source build of agent-browser in every bundle and CI run, and keeps us on old releases that lack security fixes.

## Decision

Specular runs agent-browser as upstream ships it. The proxy holds the input that would make the page react, sends the agent's cursor to the input's own point, and forwards the input when the cursor is drawn there.

- **The binary.** `bundle-app.sh` downloads the pinned release's `agent-browser-darwin-arm64` or `-x64` and checks it against a checksum kept next to the version. The patch and `scripts/build-agent-browser.sh` go. agent-browser's core skill comes from the same release.
- **Mouse.** The proxy holds the first `Input.dispatchMouseEvent` of a gesture: a `mouseMoved` or `mousePressed` whose point differs from the cursor's by more than `NEGLIGIBLE_PX`, or which arrives after a pause in that client's input. Its `x, y` is the target. Events that follow in the same gesture pass straight through, and the cursor follows their points. So a drag's cursor traces the real path, and the release is never held.
- **Touch.** `Input.dispatchTouchEvent` `touchStart` works the same way.
- **Keyboard.** The proxy holds the first `keyDown`, `rawKeyDown` or `Input.insertText` after a pause, and asks the page for the focused element's box over the app's own script channel (ids from `APP_ID_BASE`). The cursor goes to its centre and the key is forwarded when it lands. With only the body focused, the key goes at once and the cursor stays put. The rest of the burst passes through, so typing 100 characters costs one lookup.
- **Frames.** Input sent on a frame's own session is in that frame's coordinates. The proxy adds the frame's offset, read the same way. If the offset cannot be read, the input goes at once and the cursor does not move.
- **Who is acting.** `GET /pages/<id>/cdp-target` already gets the CLI's `x-specular-session-id`. It answers with a devtools URL whose token names that session as well as the page, and the hub tags each connection with it. A cursor still belongs to an agent, and still crosses the canvas as the agent moves between pages.
- **The hold has a ceiling.** The cursor's travel and rest (90 ms plus 0.35 ms per screen pixel, at most 320 ms, then 40 ms) release it as before, through `Effect::AgentGo`. The hub also forwards any input held longer than one second, so a stalled loop cannot hang an agent. A client that disconnects drops what it held. As before, a page not on the canvas shown, or a shell with transitions off, gets its input at once.
- **Kept from ADR 0046.** The travel timing, an act joining a cursor already on its way to the same point, the cursor following its page's scroll, and one cursor per agent fading 10 s after its last act. `presence.rs` keeps its shape. `AgentAct` loses `session` and `action` for an agent id and a kind of input (pointer, touch, key).
- **The CLI.** Two leftovers from the Electron app go: the `/session/presence/intent` POST (`tell_cursor`, `target_query` and the labels behind it), and the `scrollintoview` run before every mutation. agent-browser scrolls the target in itself. `VALUE_FLAGS` gains the flags v0.44 added, since unknown flags are now errors.

## What is given up

- **Glances on reads.** `get text`, `is visible`, `highlight` and the other reads dispatch no input, so the cursor stays where it was. Under ADR 0046 it moved there, and a click straight after a read of the same element took 183 ms instead of 373 ms. Now that click pays the full travel. If this proves to matter, a patch of `pre_look` alone, a few dozen lines, could bring it back. Reading targets off `DOM.getContentQuads` answers is the guessing ADR 0046 turned down, and stays turned down.
- **Native `<select>`.** v0.45 sets a native select's option from script, so there is no point and no cursor move. Custom comboboxes are clicked and behave like any click. Date, colour and range inputs that `fill` sets directly behave the same way as a native select.
- **The verb in the label.** The cursor knows the kind of input, not the verb, so its labels shrink to clicking, dragging and typing. `check` reads as clicking.

## Considered

- **Rebase the patch onto v0.45**, hooking after each action resolves its point so the hook sees the settled point and nothing resolves twice. Keeps read glances and verb labels. Turned down because it is a rewrite now and again at every bump, and it keeps the source build.
- **Keep only the read hook as a patch.** Smaller, but still a fork and a source build for one feature. Left as the way back if glances are missed.
- **Hold `DOM.getNodeForLocation`**, which v0.45 sends with the press point before its delivery check, instead of the first mouse event. A page that moved during the cursor's flight would then be refused rather than pressed at the old point. Not decided, because the method may have other callers. Try it when this is built and measure.

## Consequences

- No fork. A bump is a version, a checksum and a run of `fixtures/scenarios/cef/cli-pages.sh`.
- Every verb that sends input moves the cursor, including the ones ADR 0046 left out: `mouse`, `click --button right`, `keyboard`, and the steps of a drag.
- The cursor's target is the point the page receives, by construction.
- The proxy reads `Input.*` messages and runs scripts of its own on the page. Both stay in `specular-api/src/cdp/` and the hub, with no I/O in `specular-api`.
- `Specular.willAct`, `WillAct`, `Out::Act` and the held replies in `hub.rs` go.
- To check when built: a click inside a cross-origin iframe, two agents on one page, the one-second ceiling, a drag, a long `type`, and a stock binary against a plain Chrome (unaffected, since nothing is sent to it).

## As built

Choices the decision left open, settled in the build (2026-11-29):

- **Every hold asks the page once.** A pointer hold reads the page's scroll, and a key hold reads the focused element's centre in the same script, so a click costs one round trip before its cursor sets off. The questions use ids from `LOOK_ID_BASE`, the top half of the app's range, and are asked and answered inside `PageProxy`.
- **A pause is 250 ms** (`PAUSE_MS`). A move or press while a button or finger is down never starts a gesture.
- **A connection that names no session is never held** and has no cursor, as with the canvas verbs. The agent id is the whole `x-specular-session-id`.
- **The kinds of input are press, drag and key.** Pointer against touch had no reader. A hover reads "clicking".
- **A frame session** is known from `Target.attachedToTarget`, and its offset is read with `DOM.getFrameOwner` and `DOM.getBoxModel`, then kept for the rest of the gesture.
- **The ceiling** is a thread of the hub that sleeps until the oldest hold is a second old.
- **agent-browser v0.45 needed more of the CLI than the decision lists.** A daemon's session name may hold no colon and must keep its socket path short, so each is `specular-<hash>` of the session and page. The binary finds its skill only through `AGENT_BROWSER_SKILLS_DIR`, which the CLI sets. `snapshot --format` is gone.
