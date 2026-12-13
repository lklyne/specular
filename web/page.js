// What every part of the web viewer's page shares: its elements, its state,
// the status line, the stored name and the server's API.

const NAME_KEY = "specular.name";

export const $ = (id) => document.getElementById(id);
export const canvas = $("canvas");
const status = $("status");

export const state = {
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

export function show(message, isError = false) {
  status.textContent = message;
  status.classList.toggle("error", isError);
}

/** A note over the canvas that goes by itself. */
let noteTimer = null;
export function note(message) {
  show(message);
  clearTimeout(noteTimer);
  noteTimer = setTimeout(() => status.textContent === message && show(""), 4000);
}

export function storedName() {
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

export async function api(path, { method = "GET", body } = {}) {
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

export function sizeCanvas() {
  const rect = canvas.getBoundingClientRect();
  const scale = window.devicePixelRatio || 1;
  canvas.width = Math.max(1, Math.round(rect.width * scale));
  canvas.height = Math.max(1, Math.round(rect.height * scale));
  return { rect, scale };
}

export function resize() {
  const { rect, scale } = sizeCanvas();
  state.viewer?.resize(rect.width, rect.height, scale);
}

export function askName() {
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
