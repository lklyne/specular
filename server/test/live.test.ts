import { afterEach, beforeEach, describe, expect, it } from "vitest";
import * as Y from "yjs";

import { bootServerHarness, type ServerHarness } from "./harness";
import { connect, createLink, ownedEditDoc } from "./helpers";

const STATE = 0;
const UPDATE = 1;
const PRESENCE = 2;
/** `MAX_FRAME_BYTES`, `CANNOT_EDIT` and `REVOKED` in live-room.ts, which only loads inside workerd. */
const MAX_FRAME_BYTES = 2 * 1024 * 1024;
const CANNOT_EDIT = 4003;
const REVOKED = 4004;

/** One peer's socket into a room, with every frame it has had. */
class Peer {
  frames: Uint8Array[] = [];
  closed: { code: number } | null = null;
  private waiters: (() => void)[] = [];

  private constructor(readonly socket: WebSocket) {
    socket.binaryType = "arraybuffer";
    socket.addEventListener("message", (event) => {
      this.frames.push(new Uint8Array(event.data as ArrayBuffer));
      this.wake();
    });
    socket.addEventListener("close", (event) => {
      this.closed = { code: event.code };
      this.wake();
    });
  }

  static async open(url: string, docId: string, token: string): Promise<Peer> {
    const socket = new WebSocket(`${url.replace(/^http/, "ws")}/docs/${docId}/live?token=${token}`);
    const peer = new Peer(socket);
    await new Promise<void>((resolve, reject) => {
      socket.addEventListener("open", () => resolve());
      socket.addEventListener("error", () => reject(new Error("socket refused")));
    });
    return peer;
  }

  /** Waits until `count` frames have come, or the socket closed. */
  async until(count: number): Promise<void> {
    while (this.frames.length < count && !this.closed) {
      await new Promise<void>((resolve) => {
        this.waiters.push(resolve);
        setTimeout(resolve, 5_000);
      });
    }
  }

  send(tag: number, payload: Uint8Array): void {
    const out = new Uint8Array(payload.length + 1);
    out[0] = tag;
    out.set(payload, 1);
    this.socket.send(out);
  }

  close(): void {
    this.socket.close();
  }

  private wake(): void {
    for (const waiter of this.waiters.splice(0)) waiter();
  }
}

/** A Y.Doc with `key` set to `value` in the `entities` map, as one update. */
function edit(doc: Y.Doc, key: string, value: string): Uint8Array {
  const before = Y.encodeStateVector(doc);
  doc.getMap("entities").set(key, value);
  return Y.encodeStateAsUpdate(doc, before);
}

/** A presence frame's payload: a pointer at `at`, or off the canvas. */
function pointer(name: string, at: [number, number] | null): Uint8Array {
  return new TextEncoder().encode(JSON.stringify({ name, at }));
}

/** The presence frames a peer has had, parsed. */
function presences(peer: Peer): Record<string, unknown>[] {
  return peer.frames
    .filter((frame) => frame[0] === PRESENCE)
    .map((frame) => JSON.parse(new TextDecoder().decode(frame.subarray(1))));
}

/** Waits for one more frame than `peer` has, or gives up after `ms`. */
async function quiet(ms = 300): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, ms));
}

function entities(update: Uint8Array): Record<string, unknown> {
  const doc = new Y.Doc();
  if (update.length) Y.applyUpdate(doc, update);
  return doc.getMap("entities").toJSON();
}

describe("a canvas's live room", () => {
  let harness: ServerHarness;

  beforeEach(async () => {
    harness = await bootServerHarness();
  });

  afterEach(async () => {
    await harness.dispose();
  });

  async function room() {
    const { principal, docId, editToken } = await ownedEditDoc(harness.url);
    const edit = await createLink(harness.url, principal.cookie, docId, "edit");
    const view = await createLink(harness.url, principal.cookie, docId, "view");
    return {
      docId,
      ownerToken: editToken,
      editToken: await connect(harness.url, edit),
      viewToken: await connect(harness.url, view),
    };
  }

  it("relays an edit peer's updates and gives a late peer everything so far", async () => {
    const { docId, ownerToken, editToken } = await room();
    const ann = await Peer.open(harness.url, docId, ownerToken);
    await ann.until(1);
    expect(ann.frames[0]).toEqual(new Uint8Array([STATE]));

    const annDoc = new Y.Doc();
    ann.send(UPDATE, edit(annDoc, "s1", "sticky"));
    const ben = await Peer.open(harness.url, docId, editToken);
    await ben.until(1);
    expect(ben.frames[0][0]).toBe(STATE);
    expect(entities(ben.frames[0].subarray(1))).toEqual({ s1: "sticky" });

    ann.send(UPDATE, edit(annDoc, "s2", "page"));
    await ben.until(2);
    expect(ben.frames[1][0]).toBe(UPDATE);
    const benDoc = new Y.Doc();
    Y.applyUpdate(benDoc, ben.frames[0].subarray(1));
    Y.applyUpdate(benDoc, ben.frames[1].subarray(1));
    expect(benDoc.getMap("entities").toJSON()).toEqual({ s1: "sticky", s2: "page" });
    // A peer does not get its own update back.
    expect(ann.frames).toHaveLength(1);
    ann.close();
    ben.close();
  });

  it("lets a view link listen but not edit", async () => {
    const { docId, ownerToken, viewToken } = await room();
    const viewer = await Peer.open(harness.url, docId, viewToken);
    await viewer.until(1);
    const owner = await Peer.open(harness.url, docId, ownerToken);
    await owner.until(1);
    owner.send(UPDATE, edit(new Y.Doc(), "s1", "sticky"));
    await viewer.until(2);
    expect(entities(viewer.frames[1].subarray(1))).toEqual({ s1: "sticky" });

    viewer.send(UPDATE, edit(new Y.Doc(), "s9", "vandal"));
    await viewer.until(99);
    expect(viewer.closed?.code).toBe(CANNOT_EDIT);
    const late = await Peer.open(harness.url, docId, ownerToken);
    await late.until(1);
    expect(entities(late.frames[0].subarray(1))).toEqual({ s1: "sticky" });
    owner.close();
    late.close();
  });

  it("closes an edit link's open sockets when it is revoked or reset", async () => {
    const { principal, docId, editToken: ownerToken } = await ownedEditDoc(harness.url);
    const links = `${harness.url}/docs/${docId}/links`;
    const headers = { cookie: principal.cookie };
    const viewLink = await createLink(harness.url, principal.cookie, docId, "view");
    const owner = await Peer.open(harness.url, docId, ownerToken);
    const viewer = await Peer.open(harness.url, docId, await connect(harness.url, viewLink));

    const revoked = await createLink(harness.url, principal.cookie, docId, "edit");
    const a = await Peer.open(harness.url, docId, await connect(harness.url, revoked));
    await Promise.all([owner.until(1), viewer.until(1), a.until(1)]);
    await fetch(`${links}/${revoked.grantId}`, { method: "DELETE", headers });
    await a.until(99);
    expect(a.closed?.code).toBe(REVOKED);

    // A link made after the revoke is a new grant, closed by its own reset.
    const reset = await createLink(harness.url, principal.cookie, docId, "edit");
    const b = await Peer.open(harness.url, docId, await connect(harness.url, reset));
    await b.until(1);
    await fetch(`${links}/${reset.grantId}/reset`, { method: "POST", headers });
    await b.until(99);
    expect(b.closed?.code).toBe(REVOKED);

    // Sockets from other grants stay and still hear edits, after the
    // presence that said each closed socket's cursor is gone.
    owner.send(UPDATE, edit(new Y.Doc(), "s1", "sticky"));
    await viewer.until(viewer.frames.length + 1);
    const update = viewer.frames.find((frame) => frame[0] === UPDATE);
    expect(entities(update!.subarray(1))).toEqual({ s1: "sticky" });
    expect(viewer.closed).toBeNull();
    expect(owner.closed).toBeNull();
    owner.close();
    viewer.close();
  });

  it("refuses a socket without a token for this canvas", async () => {
    const { docId } = await room();
    const other = await room();
    await expect(Peer.open(harness.url, docId, "nope")).rejects.toThrow();
    await expect(Peer.open(harness.url, docId, other.ownerToken)).rejects.toThrow();
  });

  it("closes a peer that sends a frame past the limit", async () => {
    const { docId, ownerToken } = await room();
    const owner = await Peer.open(harness.url, docId, ownerToken);
    await owner.until(1);
    owner.send(UPDATE, new Uint8Array(MAX_FRAME_BYTES));
    await owner.until(99);
    expect(owner.closed?.code).toBe(4009);
    const late = await Peer.open(harness.url, docId, ownerToken);
    await late.until(1);
    expect(late.frames[0]).toEqual(new Uint8Array([STATE]));
    late.close();
  });

  it("keeps every update when it merges them into one", async () => {
    const { docId, ownerToken } = await room();
    const owner = await Peer.open(harness.url, docId, ownerToken);
    await owner.until(1);
    const doc = new Y.Doc();
    const wanted: Record<string, string> = {};
    for (let i = 0; i < 100; i++) {
      owner.send(UPDATE, edit(doc, `s${i}`, `n${i}`));
      wanted[`s${i}`] = `n${i}`;
    }
    // A listener that joins after the last send has every update in order.
    const probe = await Peer.open(harness.url, docId, ownerToken);
    await probe.until(1);
    expect(entities(probe.frames[0].subarray(1))).toEqual(wanted);
    owner.close();
    probe.close();
  });

  describe("presence", () => {
    it("passes a pointer on to the others, never back, and from a view link too", async () => {
      const { docId, ownerToken, viewToken } = await room();
      const owner = await Peer.open(harness.url, docId, ownerToken);
      const viewer = await Peer.open(harness.url, docId, viewToken);
      await Promise.all([owner.until(1), viewer.until(1)]);

      viewer.send(PRESENCE, pointer("  Ada  ", [12.5, -40]));
      await owner.until(2);
      const [moved] = presences(owner);
      expect(moved).toMatchObject({ name: "Ada", at: [12.5, -40] });
      expect(typeof moved.peer).toBe("string");

      owner.send(PRESENCE, pointer("Owner", null));
      await viewer.until(2);
      expect(presences(viewer)).toEqual([{ peer: expect.any(String), name: "Owner", at: null }]);
      expect(presences(viewer)[0].peer).not.toBe(moved.peer);
      await quiet();
      // Nobody gets their own pointer back, and the view link stays open.
      expect(presences(owner)).toHaveLength(1);
      expect(viewer.closed).toBeNull();
      owner.close();
      viewer.close();
    });

    it("tells a late peer where the others point, keeps none of it, and says when one goes", async () => {
      const { docId, ownerToken, editToken } = await room();
      const ann = await Peer.open(harness.url, docId, ownerToken);
      const ben = await Peer.open(harness.url, docId, editToken);
      await Promise.all([ann.until(1), ben.until(1)]);
      ann.send(PRESENCE, pointer("Ann", [1, 2]));
      ben.send(PRESENCE, pointer("Ben", [3, 4]));
      ben.send(PRESENCE, pointer("Ben", null));
      await ann.until(3);

      const cal = await Peer.open(harness.url, docId, editToken);
      await cal.until(2);
      await quiet();
      // The room's state is still empty: presence is not an update.
      expect(cal.frames[0]).toEqual(new Uint8Array([STATE]));
      // Only Ann's pointer is on the canvas; Ben's left it.
      expect(presences(cal)).toEqual([{ peer: expect.any(String), name: "Ann", at: [1, 2] }]);
      const annId = presences(cal)[0].peer;

      ann.close();
      await cal.until(3);
      expect(presences(cal)[1]).toEqual({ peer: annId, gone: true });

      const dan = await Peer.open(harness.url, docId, editToken);
      await dan.until(1);
      await quiet();
      expect(dan.frames).toEqual([new Uint8Array([STATE])]);
      ben.close();
      cal.close();
      dan.close();
    });

    it("drops presence that is too large, malformed or too fast", async () => {
      const { docId, ownerToken, editToken } = await room();
      const sender = await Peer.open(harness.url, docId, ownerToken);
      const listener = await Peer.open(harness.url, docId, editToken);
      await Promise.all([sender.until(1), listener.until(1)]);

      sender.send(PRESENCE, pointer("x".repeat(600), [0, 0]));
      sender.send(PRESENCE, new TextEncoder().encode("not json"));
      sender.send(PRESENCE, pointer("Ann", [Number.NaN, 0]));
      await quiet();
      expect(presences(listener)).toEqual([]);
      expect(sender.closed).toBeNull();

      for (let i = 0; i < 60; i++) sender.send(PRESENCE, pointer("Ann", [i, i]));
      await quiet(500);
      const passed = presences(listener).length;
      expect(passed).toBeGreaterThan(0);
      expect(passed).toBeLessThan(30);

      // A long name is cut, not dropped.
      await quiet(600);
      sender.send(PRESENCE, pointer("y".repeat(100), [0, 0]));
      await listener.until(listener.frames.length + 1);
      expect(presences(listener).at(-1)?.name).toBe("y".repeat(40));

      // The longest name a client sends passes with any coordinates, in any
      // script, even one JSON escapes six bytes a character.
      for (const name of ["名".repeat(40), "\u0001".repeat(40)]) {
        await quiet(600);
        sender.send(PRESENCE, pointer(name, [-1.2345678901234567e308, -1.2345678901234567e-308]));
        await listener.until(listener.frames.length + 1);
        expect(presences(listener).at(-1)?.name).toBe(name);
      }
      sender.close();
      listener.close();
    });
  });
});
