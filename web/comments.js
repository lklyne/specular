// The comments sidebar: the server's comments listed as threads, the ones
// made here sent, and replies and resolving through the server's routes.

import { $, api, askName, resize, show, state, storedName } from "./page.js";

export async function refreshComments() {
  try {
    const { comments } = await api(`/docs/${state.docId}/comments`);
    state.comments = comments;
    state.viewer.set_comments(JSON.stringify(comments));
    renderThreads();
  } catch (error) {
    console.warn("comments:", error);
  }
}

export function sendNewComments() {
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
export function sendGuestChanges() {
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

export function wireSidebar() {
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

export function renderThreads() {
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
