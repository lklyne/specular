// The web viewer's page. A share link opens /c/<docId>#t=<link token>: the
// token is redeemed for a short-lived connection token, the newest published
// version of the canvas is loaded into the app's own renderer
// (native/crates/specular-web, built into ./pkg), and comments go to and come
// from the server. Every route used here is in server/src/routes.ts. The
// tools, the dock and the context menu are the app's own (chrome.js).

import { createChrome } from "./chrome.js";
import { keepToolDefaults, restoreToolDefaults, wireClipboard } from "./clipboard.js";
import { wireFiles } from "./files.js";
import { LIVE_PRESENCE, wirePresence } from "./presence.js";

const POLL_MS = 5000;
/** How far a finger may move, in CSS pixels, and still be a tap. */
const TOUCH_SLOP = 6;
/** The longest side of an svg's raster, as on the desktop. */
const SVG_MAX_SIDE = 4096;
const NAME_KEY = "specular.name";
/** The live room's frame tags (server/src/live-room.ts). */
const LIVE_STATE = 0;
const LIVE_UPDATE = 1;
/** The longest wait before the live room is tried again. */
const LIVE_MOST_BACKOFF_MS = 30_000;
/** The room's close codes for a link it will not have again (server/src/live-room.ts). */
const LIVE_CANNOT_EDIT = 4003;
const LIVE_REVOKED = 4004;
const NO_LONGER_WORKS = "This link no longer works. Ask whoever shared it for a new one.";
/** How long, in ms, and how far, in CSS pixels, a press may be from the last and still add to its clicks. */
const MULTI_CLICK_MS = 500;
const MULTI_CLICK_SLOP = 4;

const $ = (id) => document.getElementById(id);
const canvas = $("canvas");
const status = $("status");

const state = {
  docId: null,
  /** What the link allows: view, comment or edit. */
  scope: null,
  token: null,
  /** The share link's own token, redeemed again when the live room drops. */
  linkToken: null,
  canComment: false,
  viewer: null,
  /** The server's comments, oldest first. */
  comments: [],
  /** Comments made here that are on their way to the server. */
  sending: [],
  showResolved: false,
  focused: null,
  /** The zoom the readout shows. */
  zoom: null,
  /** Whether the frame drawn still has to be looked at; see `checkDrawn`. */
  checkFirstFrame: false,
  /** Where the version's live HTML pages are served; a site path is added. */
  sitesUrl: null,
  /** Each live HTML page's <iframe>, by its page's id. */
  siteFrames: new Map(),
  /** The live room's socket, while one is open or opening. */
  socket: null,
  /** An edit link's updates for the live room, held while its socket is closed. */
  liveOut: [],
  /** What a press on the canvas did as last shown: `pan` or `comment`. */
  mode: "pan",
  /** The clipboard's writes and reads (clipboard.js). */
  clipboard: null,
  /** The tool palette (chrome.js). */
  chrome: null,
  /** Dropped files' uploads and fetches by hash (files.js). */
  files: null,
  /** Live cursors to and from the room (presence.js). */
  presence: null,
};

/** `?webgl` in the address draws on WebGL2 where WebGPU would be used. */
const FORCE_WEBGL = new URLSearchParams(location.search).has("webgl");

/**
 * The viewer's module. A browser with WebGPU gets the build without WebGL2,
 * which is about 2 MB smaller; the rest get the one that can draw on either.
 */
async function loadViewer() {
  const adapter = !FORCE_WEBGL && (await navigator.gpu?.requestAdapter().catch(() => null));
  const name = adapter ? "specular_web_webgpu" : "specular_web";
  const module = await import(`./pkg/${name}.js`);
  await module.default();
  return { module, webgpu: Boolean(adapter) };
}

/** Safari, whose WebGPU drops a frame with a viewport past the canvas. */
function isSafari() {
  const agent = navigator.userAgent;
  return /AppleWebKit/.test(agent) && !/Chrome|Chromium|Edg|Firefox|FxiOS|CriOS/.test(agent);
}

/** Opens the page again drawing on WebGL2, for a browser whose WebGPU fails. */
function reopenOnWebgl(why) {
  console.warn(`WebGPU ${why}; drawing on WebGL2 instead.`);
  const url = new URL(location.href);
  url.searchParams.set("webgl", "");
  location.replace(url);
}

/**
 * Whether the frame just drawn reached the screen. Some browsers' WebGPU
 * draws without error and shows nothing, which leaves the page's own colour
 * or black. The canvas is never either, so a frame that is only those at a
 * handful of spots did not arrive. It has to be read in the task it was
 * drawn in, before the browser takes the frame away.
 */
function frameArrived() {
  const probe = document.createElement("canvas");
  probe.width = probe.height = 1;
  const context = probe.getContext("2d", { willReadFrequently: true });
  const spots = [
    [0.5, 0.5],
    [0.1, 0.9],
    [0.9, 0.9],
    [0.9, 0.2],
    [0.2, 0.2],
  ];
  return spots.some(([x, y]) => {
    context.clearRect(0, 0, 1, 1);
    context.drawImage(canvas, Math.floor(canvas.width * x), Math.floor(canvas.height * y), 1, 1, 0, 0, 1, 1);
    const [r, g, b, a] = context.getImageData(0, 0, 1, 1).data;
    return a !== 0 && r + g + b !== 0;
  });
}

function show(message, isError = false) {
  status.textContent = message;
  status.classList.toggle("error", isError);
}

/** A note over the canvas that goes by itself. */
let noteTimer = null;
function note(message) {
  show(message);
  clearTimeout(noteTimer);
  noteTimer = setTimeout(() => status.textContent === message && show(""), 4000);
}

function storedName() {
  try {
    return localStorage.getItem(NAME_KEY);
  } catch {
    return null;
  }
}

function storeName(name) {
  try {
    localStorage.setItem(NAME_KEY, name);
  } catch {
    // A private window keeps nothing; the name is asked again next time.
  }
}

async function api(path, { method = "GET", body } = {}) {
  const headers = { authorization: `Bearer ${state.token}` };
  if (body !== undefined) headers["content-type"] = "application/json";
  const res = await fetch(path, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const json = await res.json().catch(() => ({}));
  if (!res.ok) throw Object.assign(new Error(json.error || res.statusText), { status: res.status });
  return json;
}

/**
 * Follows the canvas's live room (ADR 0050): its first frame is everything
 * shared so far and each one after is an edit, so the canvas moves as the
 * desktop does. An edit link sends its own edits back (ADR 0065). A dropped
 * socket comes back with a fresh connection token, since the first one
 * lasts an hour.
 */
function connectLive(backoff = 1000) {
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
function sendLiveUpdates() {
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

async function asset(hash) {
  const res = await fetch(`/assets/${hash}`);
  if (!res.ok) throw new Error(`asset ${hash} is missing`);
  return new Uint8Array(await res.arrayBuffer());
}

/** The link's doc id and token, from /c/<docId>#t=<token>. */
function linkOf(location) {
  const match = location.pathname.match(/^\/c\/([^/]+)\/?$/);
  const token = new URLSearchParams(location.hash.slice(1)).get("t");
  return match && token ? { docId: decodeURIComponent(match[1]), token } : null;
}

async function main() {
  const link = linkOf(window.location);
  if (!link) {
    show("This link is incomplete. Ask whoever shared it for a new one.", true);
    return;
  }
  state.docId = link.docId;
  state.linkToken = link.token;
  show("Opening…");
  const redeemed = await fetch("/redeem", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ token: link.token }),
  });
  if (!redeemed.ok) {
    show(NO_LONGER_WORKS, true);
    return;
  }
  const connection = await redeemed.json();
  state.token = connection.token;

  const { manifest, scope, sitesUrl } = await api(`/docs/${state.docId}/manifest`).catch((error) => {
    throw new Error(error.status === 404 ? "Nothing has been published here yet." : error.message);
  });
  state.scope = scope;
  state.sitesUrl = sitesUrl ?? null;
  state.canComment = scope === "comment" || scope === "edit";
  $("title").textContent = manifest.title || "Untitled canvas";
  document.title = `${manifest.title || "Canvas"} · Specular`;

  const [{ module, webgpu }, canvasText] = await Promise.all([
    loadViewer(),
    asset(manifest.canvas).then((bytes) => new TextDecoder().decode(bytes)),
  ]);
  sizeCanvas();
  const seed = crypto.getRandomValues(new Uint32Array(2));
  try {
    state.viewer = await module.WebViewer.create(
      canvas,
      canvasText,
      scope,
      seed[0] * 2 ** 21 + (seed[1] >>> 11),
      FORCE_WEBGL,
    );
  } catch (error) {
    if (webgpu) return reopenOnWebgl(`could not start (${error})`);
    throw error;
  }
  state.checkFirstFrame = webgpu;
  if (webgpu && isSafari()) state.viewer.keep_viewports_inside_canvas();
  restoreToolDefaults(state.viewer);
  state.files = wireFiles({
    viewer: state.viewer,
    canvas,
    api: () => ({ docId: state.docId, token: state.token }),
    tell: note,
    fail: (message) => show(message, true),
  });
  state.presence = wirePresence({ viewer: state.viewer, socket: () => state.socket, name: storedName });
  state.clipboard = wireClipboard(state.viewer, note, (files) => state.files.paste(files));
  followTheme();
  resize();
  show("");

  if (state.sitesUrl) state.viewer.set_sites(Object.keys(manifest.sites || {}));
  loadFiles(manifest);
  state.chrome = createChrome({
    root: $("palette"),
    module,
    viewer: state.viewer,
    canvas,
    afterPress: () => state.clipboard.flush(),
    beforeComment: async () => {
      if (storedName() === null) await askName();
    },
  });
  wireInput();
  wireChrome();
  wireSidebar();
  await refreshComments();
  connectLive();
  setInterval(() => document.visibilityState === "visible" && refreshComments(), POLL_MS);
  requestAnimationFrame(frame);
}

/** Pages' snapshots and the canvas's files, as they arrive. */
function loadFiles(manifest) {
  const viewer = state.viewer;
  const pages = Object.entries(manifest.pages || {}).map(([page, snapshot]) =>
    asset(snapshot.asset)
      .then((png) => viewer.add_snapshot(page, png))
      .catch((error) => console.warn(`page ${page}:`, error)),
  );
  const files = Object.entries(manifest.files || {}).map(([path, hash]) =>
    asset(hash)
      .then((bytes) => viewer.add_file(path, bytes))
      .catch((error) => console.warn(`file ${path}:`, error)),
  );
  Promise.all([...pages, ...files]).then(() => viewer.files_complete());
}

/**
 * Draws an svg the viewer asked for, as the desktop does: filling the device
 * pixels asked for (or at its own size), keeping its proportions, and at
 * most SVG_MAX_SIDE on its longer side. An <img> draws it with no scripts
 * and nothing fetched.
 */
async function drawSvg({ image, file, width, height }) {
  const bytes = state.viewer.file_bytes(file);
  const url = bytes && URL.createObjectURL(new Blob([bytes], { type: "image/svg+xml" }));
  try {
    const img = new Image();
    img.src = url;
    await img.decode();
    const ownWidth = Math.max(1, Math.round(img.naturalWidth));
    const ownHeight = Math.max(1, Math.round(img.naturalHeight));
    let scale = width ? Math.max(width / ownWidth, height / ownHeight) : 1;
    scale = Math.min(scale, SVG_MAX_SIDE / Math.max(ownWidth, ownHeight));
    const w = Math.max(1, Math.ceil(ownWidth * scale));
    const h = Math.max(1, Math.ceil(ownHeight * scale));
    const context = new OffscreenCanvas(w, h).getContext("2d");
    context.drawImage(img, 0, 0, w, h);
    const { data } = context.getImageData(0, 0, w, h);
    state.viewer.svg_drawn(image, ownWidth, ownHeight, w, h, new Uint8Array(data.buffer));
  } catch (error) {
    console.warn(`svg ${file}:`, error);
    state.viewer.svg_failed(image);
  } finally {
    if (url) URL.revokeObjectURL(url);
  }
}

function sizeCanvas() {
  const rect = canvas.getBoundingClientRect();
  const scale = window.devicePixelRatio || 1;
  canvas.width = Math.max(1, Math.round(rect.width * scale));
  canvas.height = Math.max(1, Math.round(rect.height * scale));
  return { rect, scale };
}

function resize() {
  const { rect, scale } = sizeCanvas();
  state.viewer?.resize(rect.width, rect.height, scale);
}

function frame() {
  const viewer = state.viewer;
  try {
    const drew = viewer.frame(Date.now());
    if (drew && state.checkFirstFrame) {
      state.checkFirstFrame = false;
      if (!frameArrived()) return reopenOnWebgl("drew nothing");
    }
    if (drew) placeSites();
    showZoom();
    for (const job of viewer.take_svg_jobs()) drawSvg(job);
    canvas.style.cursor = viewer.cursor();
    sendNewComments();
    sendLiveUpdates();
    state.presence.flush();
    sendGuestChanges();
    state.files.flush();
    state.clipboard.flush();
    keepToolDefaults(viewer);
    const palette = viewer.chrome();
    if (palette) state.chrome.show(palette);
    const field = viewer.take_edit_field();
    if (field) state.chrome.focusField(field);
    showMode(viewer.mode());
    const focused = viewer.focused_comment() ?? null;
    if (focused !== state.focused) {
      state.focused = focused;
      renderThreads();
      document.querySelector(".thread.focused")?.scrollIntoView({ block: "nearest" });
    }
  } catch (error) {
    console.error(error);
  }
  requestAnimationFrame(frame);
}

/**
 * Frames each live HTML page over the canvas where its page is, laid out at
 * the page's CSS size and scaled with the zoom. The frames are on the sites
 * host, apart from this page's origin, so their scripts and storage are
 * their own. A frame is never moved in the document, which would load it
 * again; its stacking follows the canvas's.
 */
function placeSites() {
  const placed = state.viewer.site_frames();
  const shown = new Set();
  placed.forEach((site, index) => {
    shown.add(site.page);
    let frame = state.siteFrames.get(site.page);
    if (!frame) {
      frame = document.createElement("iframe");
      frame.sandbox = "allow-scripts allow-same-origin allow-forms";
      frame.referrerPolicy = "no-referrer";
      frame.title = site.file;
      frame.src = state.sitesUrl + site.file.split("/").map(encodeURIComponent).join("/");
      $("sites").append(frame);
      state.siteFrames.set(site.page, frame);
    }
    frame.style.width = `${site.width}px`;
    frame.style.height = `${site.height}px`;
    frame.style.transform = `translate(${site.x}px, ${site.y}px) scale(${site.scale})`;
    frame.style.visibility = site.visible ? "visible" : "hidden";
    frame.style.zIndex = String(index);
    frame.classList.toggle("active", site.active);
  });
  for (const [page, frame] of state.siteFrames) {
    if (shown.has(page)) continue;
    frame.remove();
    state.siteFrames.delete(page);
  }
}

// ---- Input -----------------------------------------------------------------

function modifiers(event) {
  return (event.shiftKey ? 1 : 0) | (event.ctrlKey ? 2 : 0) | (event.altKey ? 4 : 0) | (event.metaKey ? 8 : 0);
}

function local(event) {
  const rect = canvas.getBoundingClientRect();
  return [event.clientX - rect.left, event.clientY - rect.top];
}

function editingText(event) {
  const target = event.target;
  return target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement;
}

/**
 * Touch: one finger is the mouse, two pan and pinch-zoom the canvas. A
 * finger's press waits until it moves or lifts, so a second finger landing
 * makes a pinch rather than a tap or the start of a comment.
 */
function touchInput(viewer) {
  const fingers = new Map();
  let waiting = null;
  let pressed = null;
  let gesture = null;
  const spanOf = () => {
    const [[ax, ay], [bx, by]] = [...fingers.values()];
    return { x: (ax + bx) / 2, y: (ay + by) / 2, apart: Math.hypot(bx - ax, by - ay) || 1 };
  };
  const press = () => {
    viewer.pointer("down", ...waiting.at, 0, 0, 1);
    pressed = waiting.id;
    waiting = null;
  };
  return {
    down(event) {
      fingers.set(event.pointerId, local(event));
      if (fingers.size === 1 && !gesture) {
        waiting = { id: event.pointerId, at: local(event) };
      } else if (fingers.size === 2 && pressed === null) {
        waiting = null;
        gesture = spanOf();
      }
    },
    move(event) {
      if (!fingers.has(event.pointerId)) return;
      fingers.set(event.pointerId, local(event));
      if (gesture && fingers.size >= 2) {
        const now = spanOf();
        viewer.touch_gesture(now.x, now.y, now.x - gesture.x, now.y - gesture.y, now.apart / gesture.apart);
        gesture = now;
        return;
      }
      if (waiting?.id === event.pointerId) {
        const [x, y] = local(event);
        if (Math.hypot(x - waiting.at[0], y - waiting.at[1]) < TOUCH_SLOP) return;
        press();
      }
      if (pressed === event.pointerId) viewer.pointer("move", ...local(event), 0, 0, 0);
    },
    up(event) {
      fingers.delete(event.pointerId);
      if (waiting?.id === event.pointerId) press();
      if (pressed === event.pointerId) {
        viewer.pointer("up", ...local(event), 0, 0, 1);
        pressed = null;
      }
      // The gesture lasts until every finger has lifted.
      if (fingers.size === 0) gesture = null;
    },
  };
}

/**
 * Counts a mouse press's clicks, 2 for the second of a double click. A
 * pointer event's `detail` is not the count in every browser, so presses
 * close together in time and place are counted here.
 */
function clickCounter() {
  let last = null;
  return (event) => {
    const [x, y] = local(event);
    const near =
      last &&
      last.button === event.button &&
      event.timeStamp - last.at < MULTI_CLICK_MS &&
      Math.hypot(x - last.x, y - last.y) < MULTI_CLICK_SLOP;
    const count = near ? last.count + 1 : 1;
    last = { x, y, at: event.timeStamp, button: event.button, count };
    return count;
  };
}

function wireInput() {
  const viewer = state.viewer;
  const touch = touchInput(viewer);
  const countClicks = clickCounter();
  let clicks = 1;
  canvas.addEventListener("pointerdown", (event) => {
    canvas.focus();
    canvas.setPointerCapture(event.pointerId);
    event.preventDefault();
    if (event.pointerType === "touch") return touch.down(event);
    clicks = countClicks(event);
    viewer.pointer("down", ...local(event), event.button, modifiers(event), clicks);
  });
  canvas.addEventListener("pointermove", (event) => {
    if (event.pointerType === "touch") return touch.move(event);
    viewer.pointer("move", ...local(event), event.button, modifiers(event), 0);
  });
  canvas.addEventListener("pointerup", (event) => {
    if (event.pointerType === "touch") return touch.up(event);
    viewer.pointer("up", ...local(event), event.button, modifiers(event), clicks);
  });
  canvas.addEventListener("pointercancel", (event) => {
    if (event.pointerType === "touch") return touch.up(event);
    viewer.pointer("up", ...local(event), event.button, modifiers(event), clicks);
  });
  canvas.addEventListener("pointerleave", (event) => {
    if (!canvas.hasPointerCapture(event.pointerId)) {
      viewer.pointer("leave", ...local(event), 0, modifiers(event), 0);
    }
  });
  canvas.addEventListener("contextmenu", (event) => event.preventDefault());
  canvas.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      const unit = event.deltaMode === 1 ? 40 : event.deltaMode === 2 ? canvas.clientHeight : 1;
      viewer.pointer("move", ...local(event), 0, modifiers(event), 0);
      viewer.wheel(event.deltaX * unit, event.deltaY * unit, modifiers(event));
    },
    { passive: false },
  );
  const key = (pressed) => (event) => {
    if (editingText(event) || document.querySelector("dialog[open]")) return;
    if (viewer.key(event.code, event.key, pressed, event.repeat, modifiers(event))) {
      // A copy or cut lets the key's own clipboard event follow.
      if (!state.clipboard.flush()) event.preventDefault();
      return;
    }
    if (!pressed || event.metaKey || event.ctrlKey || event.altKey || viewer.can_edit()) return;
    if (event.key === "c" || event.key === "C") state.chrome.press("tool.comment");
    else if (event.key === "v" || event.key === "V" || event.key === "h") state.chrome.press("tool.select");
  };
  window.addEventListener("keydown", key(true));
  window.addEventListener("keyup", key(false));
  new ResizeObserver(resize).observe(canvas);
}

/** The canvas in the browser's theme, as the app follows the system's. */
function followTheme() {
  const dark = window.matchMedia("(prefers-color-scheme: dark)");
  state.viewer.set_dark(dark.matches);
  dark.addEventListener("change", (event) => state.viewer.set_dark(event.matches));
}

// ---- The tab row -----------------------------------------------------------

function showZoom() {
  const zoom = Math.round(state.viewer.zoom() * 100);
  if (zoom === state.zoom) return;
  state.zoom = zoom;
  $("zoom-level").textContent = `${zoom}%`;
}

/** A button that opens `panel` under it, closed by a click elsewhere or Esc. */
function opens(button, panel) {
  const set = (open) => {
    panel.hidden = !open;
    button.setAttribute("aria-expanded", String(open));
  };
  button.addEventListener("click", () => set(panel.hidden));
  document.addEventListener("pointerdown", (event) => {
    if (!panel.hidden && !panel.contains(event.target) && !button.contains(event.target)) set(false);
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !panel.hidden) set(false);
  });
  return () => set(false);
}

/** Who a link lets in, as the desktop's Share popover says it. */
const ACCESS = {
  edit: "Anyone with the link can edit",
  comment: "Anyone with the link can comment",
  view: "Anyone with the link can view",
};

function wireChrome() {
  const viewer = state.viewer;
  const closeZoom = opens($("zoom"), $("zoom-menu"));
  const steps = {
    in: () => viewer.zoom_step(true),
    out: () => viewer.zoom_step(false),
    reset: () => viewer.zoom_reset(),
    fit: () => viewer.zoom_to_fit(),
  };
  for (const item of $("zoom-menu").querySelectorAll("[data-zoom]")) {
    item.addEventListener("click", () => {
      steps[item.dataset.zoom]();
      closeZoom();
      canvas.focus();
    });
  }

  opens($("share"), $("share-popover"));
  $("share-access").textContent = ACCESS[state.scope] ?? ACCESS.view;
  const copy = $("copy-link");
  copy.addEventListener("click", async () => {
    // The link this page was opened with: a visitor cannot make others.
    const link = new URL(location.href);
    link.searchParams.delete("webgl");
    await navigator.clipboard.writeText(link.href);
    copy.textContent = "Copied";
    setTimeout(() => (copy.textContent = "Copy link"), 1500);
  });
}

/** Shows how to comment while a press on the canvas comments. */
function showMode(mode) {
  if (mode === state.mode) return;
  state.mode = mode;
  $("hint").hidden = mode !== "comment";
}

function askName() {
  const dialog = $("name-dialog");
  const input = $("name-input");
  input.value = storedName() || "";
  return new Promise((resolve) => {
    dialog.addEventListener(
      "close",
      () => {
        const name = dialog.returnValue === "ok" ? input.value.trim() : "";
        storeName(name);
        state.presence.rename();
        resolve(name);
      },
      { once: true },
    );
    dialog.showModal();
  });
}

// ---- Comments --------------------------------------------------------------

async function refreshComments() {
  try {
    const { comments } = await api(`/docs/${state.docId}/comments`);
    state.comments = comments;
    state.viewer.set_comments(JSON.stringify(comments));
    renderThreads();
  } catch (error) {
    console.warn("comments:", error);
  }
}

function sendNewComments() {
  const fresh = JSON.parse(state.viewer.take_new_comments());
  for (const annotation of fresh) {
    state.sending.push(annotation);
    renderThreads();
    api(`/docs/${state.docId}/comments`, {
      method: "POST",
      body: { annotation, authorName: storedName() || undefined },
    })
      .catch((error) => show(`Your comment was not saved: ${error.message}`, true))
      .finally(() => {
        state.sending = state.sending.filter((each) => each.id !== annotation.id);
        refreshComments();
      });
  }
}

/**
 * Sends what an edit link did to the server's comments on the canvas: they
 * are not the room's, so resolving or deleting one goes to the server's
 * comment routes, and the next list shows it so.
 */
function sendGuestChanges() {
  const changes = JSON.parse(state.viewer.take_guest_changes());
  for (const change of changes) {
    const path = `/docs/${state.docId}/comments/${encodeURIComponent(change.id)}`;
    const sent =
      change.change === "deleted"
        ? api(path, { method: "DELETE" })
        : api(path, { method: "PATCH", body: { status: change.status } });
    sent.catch((error) => show(`The comment was not changed: ${error.message}`, true)).finally(refreshComments);
  }
}

function wireSidebar() {
  const sidebar = $("sidebar");
  const toggle = $("toggle-comments");
  toggle.addEventListener("click", () => {
    sidebar.hidden = !sidebar.hidden;
    toggle.setAttribute("aria-expanded", String(!sidebar.hidden));
    resize();
  });
  $("show-resolved").addEventListener("change", (event) => {
    state.showResolved = event.target.checked;
    renderThreads();
  });
}

const done = (comment) => comment.status === "resolved" || comment.status === "dismissed";

function when(iso) {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  const minutes = Math.round((Date.now() - date.getTime()) / 60000);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes}m ago`;
  if (minutes < 60 * 24) return `${Math.round(minutes / 60)}h ago`;
  return date.toLocaleDateString();
}

function who(entry) {
  if (entry.authorName) return entry.authorName;
  if (entry.author === "agent") return "Agent";
  return entry.via === "web" ? "Guest" : "Owner";
}

function element(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children.filter((child) => child !== null && child !== undefined));
  return node;
}

function renderThreads() {
  // What the canvas shows: the comments it was published with, the server's,
  // and the ones on their way there.
  const all = JSON.parse(state.viewer.comments());
  const listed = new Set(state.comments.map((comment) => comment.id));
  const sending = new Set(state.sending.map((comment) => comment.id));
  for (const comment of all) {
    comment.sending = sending.has(comment.id) && !listed.has(comment.id);
    comment.onServer = listed.has(comment.id);
  }
  const open = all.filter((comment) => !done(comment)).length;
  $("count").textContent = open ? String(open) : "";
  const shown = all.filter((comment) => state.showResolved || !done(comment));
  shown.sort((a, b) => String(b.createdAt).localeCompare(String(a.createdAt)));
  $("empty").hidden = shown.length > 0;
  $("threads").replaceChildren(...shown.map(thread));
}

function thread(comment) {
  const item = element("li", {
    className: `thread${comment.id === state.focused ? " focused" : ""}${done(comment) ? " resolved" : ""}`,
  });
  item.addEventListener("click", (event) => {
    if (event.target.closest(".actions")) return;
    state.viewer.reveal_comment(comment.id);
  });
  item.append(
    element(
      "div",
      { className: "meta" },
      element("span", { className: "who", textContent: comment.sending ? "You" : who(comment) }),
      element("span", { textContent: comment.sending ? "sending…" : when(comment.createdAt) }),
      done(comment) ? element("span", { className: "state", textContent: "Resolved" }) : null,
    ),
    element("p", { className: "text", textContent: comment.text }),
  );
  if (comment.replies?.length) {
    item.append(
      element(
        "ul",
        { className: "replies" },
        ...comment.replies.map((reply) =>
          element(
            "li",
            {},
            element(
              "div",
              { className: "meta" },
              element("span", { className: "who", textContent: who(reply) }),
              element("span", { textContent: when(reply.timestamp) }),
            ),
            element("p", { className: "text", textContent: reply.text }),
          ),
        ),
      ),
    );
  }
  // Replies and resolving go through the server, which only holds the
  // comments made on the web; the desktop's own are answered there.
  if (state.canComment && comment.onServer) item.append(actions(comment));
  return item;
}

function actions(comment) {
  const input = element("input", { placeholder: "Reply…", maxLength: 10000 });
  const reply = element("button", { type: "submit", className: "secondary", textContent: "Reply" });
  const resolve = element("button", {
    type: "button",
    className: "secondary",
    textContent: done(comment) ? "Reopen" : "Resolve",
  });
  const form = element("form", { className: "actions" }, input, reply, resolve);
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const text = input.value.trim();
    if (!text) return;
    if (storedName() === null) await askName();
    input.disabled = true;
    await api(`/docs/${state.docId}/comments/${encodeURIComponent(comment.id)}/replies`, {
      method: "POST",
      body: { text, authorName: storedName() || undefined },
    }).catch((error) => show(`Your reply was not saved: ${error.message}`, true));
    refreshComments();
  });
  resolve.addEventListener("click", async () => {
    await api(`/docs/${state.docId}/comments/${encodeURIComponent(comment.id)}`, {
      method: "PATCH",
      body: { status: done(comment) ? "pending" : "resolved" },
    }).catch((error) => show(error.message, true));
    refreshComments();
  });
  return form;
}

main().catch((error) => {
  console.error(error);
  show(error.message || String(error), true);
});
