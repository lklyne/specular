// The canvas's input: mouse, touch, wheel and keys, handed to the viewer.

import { canvas, resize, state } from "./page.js";

/** How far a finger may move, in CSS pixels, and still be a tap. */
const TOUCH_SLOP = 6;
/** How long, in ms, and how far, in CSS pixels, a press may be from the last and still add to its clicks. */
const MULTI_CLICK_MS = 500;
const MULTI_CLICK_SLOP = 4;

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

export function wireInput() {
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
