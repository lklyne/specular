// Live cursors (ADR 0066): once the canvas is live, where this page's
// pointer is goes to the room, and everyone else's comes back and is drawn
// by the app. The viewer decides what to send and how often; this file only
// carries it. Presence is never kept: a frame that finds the socket closed
// waits, and only the newest waiting one goes once it opens.

/** The live room's presence frame tag (server/src/live-room.ts). */
export const LIVE_PRESENCE = 2;

const ANIMALS = ["Otter", "Heron", "Lynx", "Fox", "Badger", "Wren", "Moth", "Hare", "Newt", "Owl"];

/** A name for someone who has not given one, kept for this page. */
function friendlyName() {
  const pick = crypto.getRandomValues(new Uint32Array(1))[0] % ANIMALS.length;
  return `Anonymous ${ANIMALS[pick]}`;
}

/**
 * Wires the viewer's presence to the room. `socket` gives the socket of the
 * moment, or null; `name` the name the person gave, if any.
 */
export function wirePresence({ viewer, socket, name }) {
  const fallback = friendlyName();
  const encoder = new TextEncoder();
  let waiting = null;

  /** The person's name, or the page's own when they gave none. */
  function rename() {
    viewer.set_presence_name(name() || fallback);
  }
  rename();

  // A pointer in another window or tab is not on this canvas.
  const leave = () => viewer.pointer("leave", 0, 0, 0, 0, 0);
  window.addEventListener("blur", leave);
  document.addEventListener("visibilitychange", () => document.visibilityState === "hidden" && leave());

  return {
    rename,
    /** Sends what the viewer has for the room, once a frame. */
    flush() {
      waiting = viewer.take_presence() ?? waiting;
      const open = socket();
      if (waiting === null || open?.readyState !== WebSocket.OPEN) return;
      const payload = encoder.encode(waiting);
      const frame = new Uint8Array(payload.length + 1);
      frame[0] = LIVE_PRESENCE;
      frame.set(payload, 1);
      open.send(frame);
      waiting = null;
    },
    /** A presence frame's payload from the room. */
    receive(payload) {
      viewer.live_presence(payload);
    },
    /** The socket closed: the room's people are forgotten until it is back. */
    dropped() {
      viewer.live_dropped();
    },
  };
}
