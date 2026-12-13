import { DurableObject } from "cloudflare:workers";
import * as Y from "yjs";

import type { Scope } from "./db";
import type { Env } from "./env";
import { allow, freshPresence, gone, type PresenceState, relayed } from "./presence";

/**
 * The live room of one shared canvas (ADR 0050): every edit peer's yrs
 * updates, kept and passed on to every other peer. The room never builds
 * the document; it only merges updates, so it holds no canvas logic.
 *
 * Frames are binary, a tag byte then the payload:
 *  - `STATE` (server → peer, once on connect): every update so far, merged.
 *    Empty when nobody has shared the canvas yet.
 *  - `UPDATE` (both ways): one yrs v1 update. Only edit peers may send one.
 *  - `PRESENCE` (both ways): where a peer's pointer is, as JSON
 *    (`presence.ts`, ADR 0066). Any peer may send one. It is passed on and
 *    never stored; a new socket gets every other peer's last one after
 *    `STATE`.
 */
export const STATE = 0;
export const UPDATE = 1;
export const PRESENCE = 2;

/** The close code for a peer that sent an update and may not edit. */
export const CANNOT_EDIT = 4003;
/** The close code for a peer whose link was revoked or reset. */
export const REVOKED = 4004;

/** Past this many stored updates the room merges them into one row. */
const COMPACT_AFTER = 64;

/** The largest frame a peer may send. */
export const MAX_FRAME_BYTES = 2 * 1024 * 1024;

/** The most a room keeps, merged. Past it the room takes no more edits. */
export const MAX_ROOM_BYTES = 64 * 1024 * 1024;

interface Peer {
  scope: Scope;
  /** The link the peer joined through; null for the owner. */
  grantId: string | null;
  presence: PresenceState;
}

export class LiveRoom extends DurableObject<Env> {
  /** The stored updates, read from SQLite on the first use after a wake. */
  private updates: Uint8Array[] | null = null;
  /** Their total size, kept beside them. */
  private bytes = 0;

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    ctx.storage.sql.exec(
      "CREATE TABLE IF NOT EXISTS updates (seq INTEGER PRIMARY KEY AUTOINCREMENT, data BLOB NOT NULL)",
    );
  }

  /**
   * The upgrade, already authorised by the worker, which names the scope
   * and the link it came through.
   */
  async fetch(request: Request): Promise<Response> {
    if (request.headers.get("upgrade")?.toLowerCase() !== "websocket") {
      return new Response("expected a websocket", { status: 426 });
    }
    const scope = request.headers.get("x-specular-scope") as Scope | null;
    if (!scope) return new Response("no scope", { status: 400 });

    const { 0: client, 1: server } = new WebSocketPair();
    this.ctx.acceptWebSocket(server);
    const grantId = request.headers.get("x-specular-grant");
    server.serializeAttachment({ scope, grantId, presence: freshPresence() } satisfies Peer);
    server.send(frame(STATE, this.state()));
    for (const other of this.ctx.getWebSockets()) {
      const last = other === server ? null : (other.deserializeAttachment() as Peer).presence?.last;
      if (last) server.send(frame(PRESENCE, encoder.encode(last)));
    }
    return new Response(null, { status: 101, webSocket: client });
  }

  async webSocketMessage(ws: WebSocket, message: string | ArrayBuffer): Promise<void> {
    if (typeof message === "string") return;
    if (message.byteLength > MAX_FRAME_BYTES) {
      ws.close(4009, "frame too large");
      return;
    }
    const bytes = new Uint8Array(message);
    const peer = ws.deserializeAttachment() as Peer;
    if (bytes[0] === PRESENCE) {
      this.presence(ws, peer, bytes.subarray(1));
      return;
    }
    if (bytes[0] !== UPDATE) return;
    if (peer.scope !== "edit") {
      ws.close(CANNOT_EDIT, "this link cannot edit");
      return;
    }
    const update = bytes.subarray(1);
    try {
      // Refuses bytes that are not an update before anyone else gets them.
      Y.mergeUpdates([update]);
    } catch {
      ws.close(4000, "not an update");
      return;
    }
    this.stored();
    if (this.bytes + update.length > MAX_ROOM_BYTES) {
      ws.close(4009, "this canvas is full");
      return;
    }
    this.keep(update);
    const out = frame(UPDATE, update);
    for (const other of this.ctx.getWebSockets()) {
      if (other !== ws) other.send(out);
    }
  }

  /** Passes a peer's pointer on to every other peer, unless it is malformed or too fast. */
  private presence(ws: WebSocket, peer: Peer, payload: Uint8Array): void {
    if (!peer.presence) return;
    const out = relayed(peer.presence.peer, payload);
    if (!out || !allow(peer.presence)) return;
    peer.presence.last = out.on ? out.json : null;
    ws.serializeAttachment(peer);
    this.broadcast(ws, frame(PRESENCE, encoder.encode(out.json)));
  }

  /** Tells the other peers that `ws`'s cursor is gone with it. */
  private leave(ws: WebSocket): void {
    const peer = ws.deserializeAttachment() as Peer | null;
    if (!peer?.presence) return;
    this.broadcast(ws, frame(PRESENCE, encoder.encode(gone(peer.presence.peer))));
  }

  private broadcast(from: WebSocket, out: Uint8Array): void {
    for (const other of this.ctx.getWebSockets()) {
      if (other === from) continue;
      try {
        other.send(out);
      } catch {
        // Closing; its own close is on its way.
      }
    }
  }

  /** Closes every peer that joined through `grantId`: its link was revoked or reset. */
  kick(grantId: string): void {
    for (const ws of this.ctx.getWebSockets()) {
      if ((ws.deserializeAttachment() as Peer).grantId === grantId) {
        this.leave(ws);
        ws.close(REVOKED, "this link no longer works");
      }
    }
  }

  async webSocketClose(ws: WebSocket, code: number, reason: string): Promise<void> {
    this.leave(ws);
    try {
      ws.close(code, reason);
    } catch {
      // Already closed by the runtime's own reply.
    }
  }

  async webSocketError(ws: WebSocket): Promise<void> {
    this.leave(ws);
  }

  private stored(): Uint8Array[] {
    if (!this.updates) {
      this.updates = this.ctx.storage.sql
        .exec<{ data: ArrayBuffer }>("SELECT data FROM updates ORDER BY seq")
        .toArray()
        .map((row) => new Uint8Array(row.data));
      this.bytes = this.updates.reduce((sum, u) => sum + u.length, 0);
    }
    return this.updates;
  }

  private state(): Uint8Array {
    const updates = this.stored();
    if (updates.length === 0) return new Uint8Array();
    return updates.length === 1 ? updates[0] : Y.mergeUpdates(updates);
  }

  private keep(update: Uint8Array): void {
    const updates = this.stored();
    updates.push(update.slice());
    this.bytes += update.length;
    this.ctx.storage.sql.exec("INSERT INTO updates (data) VALUES (?)", update);
    if (updates.length > COMPACT_AFTER) {
      const merged = Y.mergeUpdates(updates);
      this.ctx.storage.transactionSync(() => {
        this.ctx.storage.sql.exec("DELETE FROM updates");
        this.ctx.storage.sql.exec("INSERT INTO updates (data) VALUES (?)", merged);
      });
      this.updates = [merged];
      this.bytes = merged.length;
    }
  }
}

const encoder = new TextEncoder();

function frame(tag: number, payload: Uint8Array): Uint8Array {
  const out = new Uint8Array(payload.length + 1);
  out[0] = tag;
  out.set(payload, 1);
  return out;
}
