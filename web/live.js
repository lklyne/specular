// The canvas's live room (ADR 0050, 0065): its frames in, an edit link's
// updates out, and coming back when the socket drops.

import { $, show, state } from "./page.js";
import { LIVE_PRESENCE } from "./presence.js";

/** The live room's frame tags (server/src/live-room.ts). */
const LIVE_STATE = 0;
const LIVE_UPDATE = 1;
/** The longest wait before the live room is tried again. */
const LIVE_MOST_BACKOFF_MS = 30_000;
/** The room's close codes for a link it will not have again (server/src/live-room.ts). */
const LIVE_CANNOT_EDIT = 4003;
const LIVE_REVOKED = 4004;
export const NO_LONGER_WORKS = "This link no longer works. Ask whoever shared it for a new one.";

/**
 * Follows the canvas's live room (ADR 0050): its first frame is everything
 * shared so far and each one after is an edit, so the canvas moves as the
 * desktop does. An edit link sends its own edits back (ADR 0065). A dropped
 * socket comes back with a fresh connection token, since the first one
 * lasts an hour.
 */
export function connectLive(backoff = 1000) {
  const badge = $("live");
  const url = new URL(`/docs/${state.docId}/live`, location.href);
  url.protocol = location.protocol === "https:" ? "wss:" : "ws:";
  url.searchParams.set("token", state.token);
  const socket = new WebSocket(url);
  socket.binaryType = "arraybuffer";
  state.socket = socket;
  socket.addEventListener("message", (event) => {
    if (typeof event.data === "string") return;
    const frame = new Uint8Array(event.data);
    const payload = frame.subarray(1);
    if (frame[0] === LIVE_STATE) state.viewer.live_state(payload);
    else if (frame[0] === LIVE_UPDATE) state.viewer.live_update(payload);
    else if (frame[0] === LIVE_PRESENCE) state.presence.receive(payload);
    const live = state.viewer.is_live();
    badge.hidden = !live;
    badge.classList.remove("away");
    if (live) backoff = 1000;
  });
  socket.addEventListener("close", async (event) => {
    if (state.socket === socket) state.socket = null;
    state.presence.dropped();
    badge.classList.add("away");
    if (event.code === LIVE_REVOKED || event.code === LIVE_CANNOT_EDIT) {
      return endLive(event.code === LIVE_REVOKED ? NO_LONGER_WORKS : "This link cannot edit the canvas.");
    }
    await new Promise((resolve) => setTimeout(resolve, backoff));
    const redeemed = await fetch("/redeem", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ token: state.linkToken }),
    }).catch(() => null);
    if (redeemed?.status === 401) return endLive(NO_LONGER_WORKS);
    if (redeemed?.ok) state.token = (await redeemed.json()).token;
    connectLive(Math.min(backoff * 2, LIVE_MOST_BACKOFF_MS));
  });
}

/** The room will not have this link again: says why, and stops coming back. */
function endLive(message) {
  state.viewer.link_ended();
  $("live").hidden = true;
  show(message, true);
}

/**
 * Sends what the viewer changed to the live room, each as an update frame.
 * While the socket is closed they wait: the room merges them whenever they
 * arrive, and reconnecting sends the whole canvas anyway.
 */
export function sendLiveUpdates() {
  for (const update of state.viewer.take_live_updates()) state.liveOut.push(update);
  const socket = state.socket;
  if (!state.liveOut.length || socket?.readyState !== WebSocket.OPEN) return;
  for (const update of state.liveOut) {
    const frame = new Uint8Array(update.length + 1);
    frame[0] = LIVE_UPDATE;
    frame.set(update, 1);
    socket.send(frame);
  }
  state.liveOut = [];
}
