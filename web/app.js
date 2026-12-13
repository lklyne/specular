// The web viewer's page. A share link opens /c/<docId>#t=<link token>: the
// token is redeemed for a short-lived connection token, the newest published
// version of the canvas is loaded into the app's own renderer
// (native/crates/specular-web, built into ./pkg), and comments go to and come
// from the server. Every route used here is in server/src/routes.ts. The
// tools, the dock and the context menu are the app's own (chrome.js).

import { createChrome } from "./chrome.js";
import { keepToolDefaults, restoreToolDefaults, wireClipboard } from "./clipboard.js";
import { wireFiles } from "./files.js";
import { refreshComments, renderThreads, sendGuestChanges, sendNewComments, wireSidebar } from "./comments.js";
import { wireInput } from "./input.js";
import { connectLive, NO_LONGER_WORKS, sendLiveUpdates } from "./live.js";
import { $, api, askName, canvas, note, resize, show, sizeCanvas, state, storedName } from "./page.js";
import { wirePresence } from "./presence.js";

const POLL_MS = 5000;
/** The longest side of an svg's raster, as on the desktop. */
const SVG_MAX_SIDE = 4096;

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

main().catch((error) => {
  console.error(error);
  show(error.message || String(error), true);
});
