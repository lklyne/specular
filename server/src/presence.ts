/**
 * Live cursors in a live room (ADR 0066): where each peer's pointer is on
 * the canvas and the name it goes by. Presence is never stored: the room
 * passes it on, remembers each socket's last one for peers that join later,
 * and forgets it when the socket goes.
 *
 * A peer sends `{"name": string, "at": [x, y] | null}`, `at` in canvas
 * space and null once its pointer has left the canvas. The room sends the
 * others `{"peer": id, "name": string, "at": [x, y] | null}`, with the id it
 * gave the socket, so nobody can speak for another peer, and
 * `{"peer": id, "gone": true}` when the socket closes.
 */

/**
 * The longest name passed on; a longer one is cut. Clients cut theirs to
 * it before sending (`PeerPointer::to_json` in specular-interact).
 */
export const MAX_NAME_CHARS = 40;
/**
 * The largest presence payload a peer may send; a larger one is dropped.
 * It fits a name of `MAX_NAME_CHARS` that JSON escapes to six bytes a
 * character (240), two coordinates of 24 characters each and the frame's
 * keys, with room to spare.
 */
export const MAX_PRESENCE_BYTES = 512;
/** How many presence frames a peer may send at once, and how many more a second. */
export const PRESENCE_BURST = 10;
export const PRESENCE_PER_SECOND = 25;

/** What a socket's attachment keeps of its presence. */
export interface PresenceState {
  /** The id the room gave the socket. */
  peer: string;
  /** The last frame passed on for it, while its pointer is on the canvas. */
  last: string | null;
  /** The frames it may still send now, and when that was counted. */
  tokens: number;
  countedAt: number;
}

export function freshPresence(): PresenceState {
  const bytes = crypto.getRandomValues(new Uint8Array(6));
  const peer = Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
  return { peer, last: null, tokens: PRESENCE_BURST, countedAt: Date.now() };
}

/**
 * Takes one frame from the peer's allowance. False when it has sent too
 * many too fast, and the frame is dropped.
 */
export function allow(state: PresenceState, now = Date.now()): boolean {
  const earned = ((now - state.countedAt) / 1000) * PRESENCE_PER_SECOND;
  state.tokens = Math.min(PRESENCE_BURST, state.tokens + Math.max(0, earned));
  state.countedAt = now;
  if (state.tokens < 1) return false;
  state.tokens -= 1;
  return true;
}

/**
 * The frame to pass on for `payload` from `peer`, as JSON, or null when it
 * is too large or not a presence.
 */
export function relayed(peer: string, payload: Uint8Array): { json: string; on: boolean } | null {
  if (payload.length > MAX_PRESENCE_BYTES) return null;
  let value: unknown;
  try {
    value = JSON.parse(new TextDecoder().decode(payload));
  } catch {
    return null;
  }
  if (typeof value !== "object" || value === null) return null;
  const { name, at } = value as { name?: unknown; at?: unknown };
  if (typeof name !== "string") return null;
  let point: [number, number] | null = null;
  if (at !== null) {
    if (!Array.isArray(at) || at.length !== 2) return null;
    const [x, y] = at;
    if (typeof x !== "number" || typeof y !== "number") return null;
    if (!Number.isFinite(x) || !Number.isFinite(y)) return null;
    point = [x, y];
  }
  const cut = Array.from(name.trim()).slice(0, MAX_NAME_CHARS).join("");
  return { json: JSON.stringify({ peer, name: cut, at: point }), on: point !== null };
}

export function gone(peer: string): string {
  return JSON.stringify({ peer, gone: true });
}
