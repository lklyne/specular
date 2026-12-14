"""The `specular` CLI end to end against a running app on a scratch space.

run.sh starts the app and calls this with the CLI, the space folder and the
discovery file. Each case runs verbs as an agent would, on a canvas of its
own (made with `tab new` and shown with `tab switch`, so its writes are on
the undo stack), and asserts on what the verb printed, its exit code, the
canvas the app reads back and the .canvas file it saved.

Usage: cases.py CLI SPACE [case ...]
"""

import glob
import json
import os
import subprocess
import sys
import time
import traceback
import urllib.request

CLI, SPACE = sys.argv[1], sys.argv[2]
ONLY = set(sys.argv[3:])
DISCOVERY = os.environ["SPECULAR_DISCOVERY_FILE"]
# run.sh's scratch folder, which holds the space and is removed after the
# run: every folder a case makes goes in it.
RUN_DIR = os.path.realpath(os.path.dirname(SPACE))


def scratch_folder():
    """A new folder in the run's scratch folder."""
    import tempfile

    return tempfile.mkdtemp(dir=RUN_DIR)


class Failed(Exception):
    pass


def check(ok, message):
    if not ok:
        raise Failed(message)


def equal(got, want, what=""):
    check(got == want, f"{what}: got {got!r}, want {want!r}")


class Ran:
    def __init__(self, args, proc):
        self.args, self.code = args, proc.returncode
        self.out, self.err = proc.stdout, proc.stderr

    def json(self):
        try:
            return json.loads(self.out)
        except ValueError:
            raise Failed(f"specular {' '.join(self.args)}: not JSON:\n{self.out}{self.err}")


def cli(*args, stdin=None, code=0, env=None):
    """Runs the CLI and checks its exit code."""
    full_env = dict(os.environ, **(env or {}))
    proc = subprocess.run(
        [CLI, *args], input=stdin, capture_output=True, text=True, timeout=60, env=full_env
    )
    ran = Ran(args, proc)
    if code is not None and ran.code != code:
        raise Failed(
            f"specular {' '.join(args)} exited {ran.code}, want {code}\n"
            f"stdout: {ran.out}\nstderr: {ran.err}"
        )
    return ran


def ok(*args, stdin=None):
    return cli(*args, stdin=stdin).json()


def refused(want, *args, stdin=None, env=None):
    """The verb fails with exit 1 and `want` in its error."""
    ran = cli(*args, stdin=stdin, code=1, env=env)
    check(want in ran.err, f"specular {' '.join(args)}: wanted {want!r} in:\n{ran.err}{ran.out}")
    return ran


def http(path, body=None):
    with open(DISCOVERY) as f:
        found = json.load(f)
    request = urllib.request.Request(
        f"http://127.0.0.1:{found['port']}{path}",
        data=json.dumps(body or {}).encode(),
        headers={"x-specular-secret": found["secret"], "content-type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(request, timeout=10) as answer:
        return json.load(answer)


def undo():
    check(http("/history/undo")["ok"], "nothing to undo")


def nodes():
    return {node["id"]: node for node in ok("canvas")["nodes"]}


def node(id):
    return nodes().get(id)


def saved(name, test, what):
    """Waits for the autosave of canvas `name` to pass `test`. A canvas
    made by `tab new` is saved as `<name>-<id>.canvas`."""
    path = os.path.join(SPACE, f"{name}.canvas")
    last = None
    for _ in range(50):
        found = glob.glob(os.path.join(SPACE, glob.escape(name) + "*.canvas"))
        path = found[0] if found else path
        try:
            with open(path) as f:
                last = json.load(f)
            if test(last):
                return last
        except (OSError, ValueError):
            pass
        time.sleep(0.1)
    raise Failed(f"{path} never showed {what}; last read: {json.dumps(last)[:600]}")


def saved_ids(document):
    return {n["id"] for n in document.get("nodes", [])}


def fresh(name, notes=False):
    """A new canvas, shown, empty or with the three notes a, b, c of the
    API tests (an edge from a to b)."""
    ok("tab", "new", name)
    ok("tab", "switch", name)
    if notes:
        made = ok(
            "apply",
            stdin=json.dumps(
                {
                    "entities": [
                        {"kind": "text", "text": t, "canvasX": x, "canvasY": 0}
                        for t, x in [("one", 0), ("two", 300), ("three", 600)]
                    ]
                }
            ),
        )["created"]
        return made
    return []


CASES = []


def case(fn):
    CASES.append(fn)
    return fn


# --- reaching the app -------------------------------------------------------


@case
def help_and_discovery():
    ran = cli()
    check(ran.out.startswith("usage: specular <verb>"), ran.out)
    check("print-pdf" not in ran.out and "record" not in ran.out, "cut verbs are gone from help")
    refused(
        "Specular app is not available. Launch the app first.",
        "canvas",
        env={"SPECULAR_DISCOVERY_FILE": os.path.join(SPACE, "..", "no-such-file.json")},
    )
    with open(DISCOVERY) as f:
        found = json.load(f)
    stale = os.path.join(SPACE, "..", "stale.json")
    with open(stale, "w") as f:
        json.dump(dict(found, secret="wrong"), f)
    refused("stale credentials", "canvas", env={"SPECULAR_DISCOVERY_FILE": stale})
    with open(stale, "w") as f:
        json.dump(dict(found, version="0"), f)
    refused("version mismatch", "canvas", env={"SPECULAR_DISCOVERY_FILE": stale})


# --- tabs -------------------------------------------------------------------


@case
def tabs_are_made_shown_written_in_the_background_and_deleted():
    before = ok("tab")
    home = before["activeTab"]
    made = ok("tab", "new", "Back room")
    equal(made["name"], "Back room", "tab new")
    refused("usage: specular tab new <name>", "tab", "new")
    refused("usage: specular tab switch", "tab", "switch")
    refused("usage: specular tab [new", "tab", "rename")
    equal(ok("tab")["activeTab"], home, "a new tab leaves the user where they are")

    # A write to a background canvas lands there and is saved there.
    text = ok("add", "note", "behind", "--at", "40,40", "--tab", "Back room")["created"][0]
    check(text not in nodes(), "a --tab write stays off the active canvas")
    back = ok("canvas", "--tab", "Back room")
    check(any(n["id"] == text for n in back["nodes"]), "the background canvas holds it")
    saved("Back room", lambda d: text in saved_ids(d), "the background note")
    png = os.path.join(SPACE, "..", "behind.png")
    write_png(png, 64, 48)
    picture = ok("add", "file", png, "--tab", "Back room")["created"][0]
    copy = os.path.join(SPACE, "assets", f"{picture}.png")
    for _ in range(30):
        if os.path.exists(copy):
            break
        time.sleep(0.1)
    check(os.path.exists(copy), "a --tab add copies the image into assets")
    refused("--tab is not supported", "unlink", "e1", "--tab", "Back room")
    refused("Back nowhere", "canvas", "--tab", "Back nowhere")

    equal(ok("tab", "switch", "Back room")["activeTab"]["name"], "Back room", "switch")
    equal(ok("tab", "switch", home["id"])["activeTab"], home, "switch back by id")
    deleted = ok("tab", "delete", "Back room")
    equal(deleted["deleted"]["name"], "Back room", "tab delete")
    check(all(t["name"] != "Back room" for t in ok("tab")["tabs"]), "it is gone")


@case
def projects_open_a_repo_beside_the_space_and_close_it():
    listed = ok("project")
    equal(len(listed), 1, "the space is the one project")
    space = listed[0]
    check(not space["repo"], "the space is a plain folder")
    repo = os.path.join(os.path.dirname(SPACE), "site-repo")
    os.makedirs(os.path.join(repo, ".git"), exist_ok=True)
    with open(os.path.join(repo, ".git", "HEAD"), "w") as head:
        head.write("ref: refs/heads/main\n")
    refused("usage: specular project open <folder>", "project", "open")
    ok("project", "open", repo)
    for _ in range(50):
        listed = ok("project")
        if len(listed) == 2:
            break
        time.sleep(0.1)
    equal(len(listed), 2, "the repo is a second project")
    site = listed[1]
    equal(site["label"], "site-repo", "named for its folder")
    check(site["repo"], "it is a repo")
    equal(site["branch"], "main", "on its branch")
    equal(site["canvasFolder"], os.path.join(repo, ".specular/canvases"), "canvases apart")
    equal(site["git"], None, "the git choice waits for the person")
    made = ok("tab", "new", "Homepage", "--project", "site-repo")
    equal(made["name"], "Homepage", "a canvas in the repo")
    for _ in range(50):
        if glob.glob(os.path.join(repo, ".specular/canvases/Homepage-*.canvas")):
            break
        time.sleep(0.1)
    check(glob.glob(os.path.join(repo, ".specular/canvases/Homepage-*.canvas")), "written in the repo")
    check(not glob.glob(os.path.join(SPACE, "Homepage-*.canvas")), "not in the space")
    ok("project", "close", "site-repo")
    for _ in range(50):
        if len(ok("project")) == 1:
            break
        time.sleep(0.1)
    equal(len(ok("project")), 1, "closed")
    check(glob.glob(os.path.join(repo, ".specular/canvases/Homepage-*.canvas")), "its files stay")
    refused("the last project stays open", "project", "close", space["id"])


# --- share ------------------------------------------------------------------


@case
def share_connects_a_canvas_or_joins_in_a_new_one_and_stops():
    fresh("Shares")
    equal(ok("share")["shared"], False, "share status")
    refused("usage: specular share", "share", "nonsense")
    refused("must be a share link", "share", "join", "https://nowhere.example/doc")
    # Nothing listens on port 9: the canvas is connecting until a room answers.
    link = "http://127.0.0.1:9/c/doc#t=edit"
    equal(ok("share", link)["connecting"], True, "share <link>")
    equal(ok("share")["shared"], False, "not shared before the room answers")
    tabs = len(ok("tab")["tabs"])
    equal(ok("share", "join", link)["join"], True, "share join")
    equal(len(ok("tab")["tabs"]), tabs + 1, "joining makes a canvas")
    equal(ok("share", "stop")["shared"], False, "share stop")


# --- add, update, delete ----------------------------------------------------


@case
def add_makes_notes_documents_pages_and_files():
    fresh("Adds")
    note = ok("add", "note", "short", "--at", "0,0", "--color", "4")["created"][0]
    check(note.startswith("text_"), note)
    equal((node(note)["text"], node(note)["color"], node(note)["x"]), ("short", "4", 0), "note")

    long = "# Findings\n\nA note with a heading is a Document, not a sticky."
    doc = ok("add", "note", long)["created"][0]
    check(doc.startswith("file_"), doc)
    equal(node(doc)["file"], "Findings.md", "the document's file")
    path = os.path.join(SPACE, "Findings.md")
    for _ in range(30):
        if os.path.exists(path):
            break
        time.sleep(0.1)
    with open(path) as f:
        check("A note with a heading" in f.read(), "the .md is written")

    page = ok("add", "page", "https://example.com/a", "--preset", "9", "--landscape")["created"][0]
    p = node(page)
    equal((p["url"], p["presetIndex"]), ("https://example.com/a", 9), "page")
    check(p["width"] > p["height"], f"landscape turns the preset: {p['width']}x{p['height']}")
    laptop = ok("add", "page", "http://localhost:4321/garden", "--at", "0,2000")["created"][0]
    equal((node(laptop)["presetIndex"], node(laptop)["width"]), (6, 1280), "Laptop by default")
    refused("url must be a full URL", "add", "page", "/garden")

    png = os.path.join(SPACE, "..", "dot.png")
    write_png(png, 320, 180)
    picture = ok("add", "file", png)["created"][0]
    equal((node(picture)["width"], node(picture)["height"]), (320, 180), "sized from the image")
    check(node(picture)["file"].startswith("assets/"), node(picture)["file"])
    check(os.listdir(os.path.join(SPACE, "assets")), "copied into assets")
    refused("does-not-exist.png", "add", "file", "/nowhere/does-not-exist.png")

    for args, line in [
        (["add"], "usage: specular add <page|note|file>"),
        (["add", "page"], "usage: specular add page <url>"),
        (["add", "note"], "usage: specular add note <text>"),
        (["add", "file"], "usage: specular add file <path>"),
    ]:
        refused(line, *args)
    # New things are placed clear of each other.
    a, b = nodes()[note], nodes()[doc]
    check(a["x"] + a["width"] <= b["x"] or a["y"] + a["height"] <= b["y"] or b["x"] + b["width"] <= a["x"],
          "an unplaced note lands clear of the one before")
    saved("Adds", lambda d: {note, doc, page, picture} <= saved_ids(d), "the four creates")


@case
def update_moves_resizes_and_changes_fields_and_delete_removes():
    a, b, c = fresh("Edits", notes=True)
    equal(ok("update", a, "--at", "40,60", "--text", "changed", "--color", "2"),
          {"created": [], "updated": [a]}, "update")
    n = node(a)
    equal((n["x"], n["y"], n["text"], n["color"]), (40, 60, "changed", "2"), "updated note")
    ok("update", b, "--size", "300,240")
    equal((node(b)["width"], node(b)["height"]), (300, 240), "resized")
    refused("usage: specular update <id>", "update")
    refused("missing or unknown kind", "update", "text_nope", "--text", "x")

    page = ok("add", "page", "https://example.com/one", "--at", "0,600")["created"][0]
    ok("update", page, "--url", "https://example.com/two", "--preset", "1")
    for _ in range(20):
        if node(page)["url"] == "https://example.com/two":
            break
        time.sleep(0.1)
    equal((node(page)["url"], node(page)["presetIndex"]), ("https://example.com/two", 1), "page")

    equal(ok("delete", c), {"deleted": [c]}, "delete")
    check(node(c) is None, "deleted")
    equal(ok("delete", "text_nope"), {"deleted": []}, "an unknown id deletes nothing")
    equal(ok("delete", "--json", stdin=json.dumps([{"id": b}])), {"deleted": [b]}, "delete --json")
    refused("usage: specular delete <id>", "delete")
    undo()
    check(node(b) is not None, "undo brings it back")
    saved("Edits", lambda d: c not in saved_ids(d) and b in saved_ids(d), "the delete and the undo")


# --- the JSON door ------------------------------------------------------------


@case
def apply_creates_every_kind_in_one_undo_step():
    fresh("Apply kinds")
    seed = ok("apply", stdin=json.dumps({"entities": [
        {"kind": "text", "text": "a", "canvasX": 0, "canvasY": 0},
        {"kind": "text", "text": "b", "canvasX": 200, "canvasY": 0},
    ]}))["created"]
    done = ok("apply", stdin=json.dumps({"entities": [
        {"kind": "page", "url": "https://example.com", "presetIndex": 9, "canvasX": 0, "canvasY": 400},
        {"kind": "shape", "shapeKind": "rectangle", "text": "box", "canvasX": 400, "canvasY": 400},
        {"kind": "drawing", "canvasX": 800, "canvasY": 400, "width": 100, "height": 100,
         "strokes": [{"id": "s1", "color": "#000", "width": 2,
                      "points": [{"x": 0, "y": 0}, {"x": 50, "y": 50}]}]},
        {"kind": "group", "entityIds": seed, "label": "pair"},
        {"kind": "text", "text": "alpha", "canvasX": 200, "canvasY": 800},
        {"kind": "note", "text": "short note", "canvasX": 400, "canvasY": 800},
    ]}))
    created = done["created"]
    equal(len(created), 6, "created")
    all_nodes = nodes()
    equal([all_nodes[i]["type"] for i in created],
          ["link", "shape", "drawing", "group", "text", "text"], "types")
    equal((all_nodes[created[0]]["width"], all_nodes[created[0]]["height"]), (466, 678), "page size")
    equal(all_nodes[created[3]]["label"], "pair", "group label")
    equal(all_nodes[seed[0]]["specular"]["parentGroupId"], created[3], "grouped")
    equal((all_nodes[created[4]]["color"], all_nodes[created[4]]["x"]), ("3", 200), "a yellow sticky")

    # A bad item refuses the whole patch.
    refused("entities[1]: missing or unknown kind", "apply", stdin=json.dumps({"entities": [
        {"kind": "text", "text": "good", "canvasX": 0, "canvasY": 0},
        {"kind": "not-a-kind"},
    ]}))
    equal(len(nodes()), 8, "nothing leaked from the refused patch")
    undo()
    equal(set(nodes()), set(seed), "the six-item patch was one undo step")


@case
def apply_updates_edges_and_deletes_by_id():
    a, b, _c = fresh("Apply edits", notes=True)
    done = ok("apply", stdin=json.dumps({
        "entities": [{"kind": "text", "text": "new", "canvasX": 0, "canvasY": 400}, {"id": a, "text": "after"}],
        "edges": [{"fromEntityId": a, "toEntityId": b, "kind": "connection", "label": "v1"}],
    }))
    equal((len(done["created"]), done["updated"], len(done["edges"])), (1, [a], 1), "answer")
    edge = done["edges"][0]
    equal(node(a)["text"], "after", "an update with no kind")
    relabeled = ok("apply", stdin=json.dumps({"edges": [{"id": edge, "label": "v2"}]}))
    equal(relabeled["edges"], [edge], "edge patched in place")
    equal([e["label"] for e in ok("canvas")["edges"]], ["v2"], "one edge, relabelled")
    undo()
    equal([e["label"] for e in ok("canvas")["edges"]], ["v1"], "undo restores the label")

    gone = ok("apply", stdin=json.dumps({"delete": [a]}))
    equal(gone["deleted"], [a], "delete in a patch")
    equal(ok("canvas")["edges"], [], "an edge that lost an end goes too")

    for patch, want in [
        ("{not json", "apply: patch is not valid JSON"),
        (json.dumps({"layout": {"kind": "pile"}}), "apply: layout.kind: expected 'row' | 'column' | 'grid'"),
        (json.dumps({"entities": {}}), "entities: expected an array"),
        ("", "usage: specular apply"),
    ]:
        refused(want, "apply", stdin=patch)


@case
def apply_round_trips_styling_and_moves_carry_their_contents():
    fresh("Apply styling")
    shape = ok("apply", stdin=json.dumps({"entities": [{
        "kind": "shape", "shapeKind": "rectangle", "canvasX": 0, "canvasY": 0,
        "fillStyle": "solid", "borderStyle": "solid", "borderColor": "4", "strokeWidth": 3,
        "textAlign": "center", "textVerticalAlign": "middle",
    }]}))["created"][0]

    def styling():
        n = node(shape)
        s = n["specular"]
        return [s["fillStyle"], s["textAlign"], s["textVerticalAlign"],
                n["borderStyle"], n["borderColor"], n["strokeWidth"]]

    seeded = ["solid", "center", "middle", "solid", "4", 3]
    equal(styling(), seeded, "seeded styling")
    ok("apply", stdin=json.dumps({"entities": [{
        "id": shape, "fillStyle": "none", "borderStyle": "none", "borderColor": "1",
        "strokeWidth": 1, "textAlign": "right", "textVerticalAlign": "bottom",
    }]}))
    equal(styling(), ["none", "right", "bottom", "none", "1", 1], "restyled")
    undo()
    equal(styling(), seeded, "undo restores the styling")

    drawing = ok("apply", stdin=json.dumps({"entities": [{
        "kind": "drawing", "canvasX": 0, "canvasY": 400, "width": 100, "height": 100,
        "strokes": [{"id": "s", "color": "#000", "width": 2, "points": [{"x": 10, "y": 420}]}],
    }]}))["created"][0]
    before = node(drawing)
    ok("update", drawing, "--at", "300,800")
    moved = node(drawing)
    dx, dy = moved["x"] - before["x"], moved["y"] - before["y"]
    equal((moved["x"], moved["y"]), (300, 800), "drawing moved")
    p0, p1 = before["strokes"][0]["points"][0], moved["strokes"][0]["points"][0]
    equal((p1["x"] - p0["x"], p1["y"] - p0["y"]), (dx, dy), "its strokes went with it")

    texts = ok("apply", stdin=json.dumps({"entities": [
        {"kind": "text", "text": "a", "canvasX": 1000, "canvasY": 0},
        {"kind": "text", "text": "b", "canvasX": 1040, "canvasY": 0},
    ]}))["created"]
    group = ok("group", *texts, "--label", "g")
    gid = group["id"]
    equal(group["entityIds"], texts, "group answer")
    g0, a0 = node(gid), node(texts[0])
    ok("update", gid, "--at", f"{g0['x'] + 100},{g0['y'] + 50}")
    a1 = node(texts[0])
    equal((a1["x"] - a0["x"], a1["y"] - a0["y"]), (100, 50), "a group move carries its members")
    undo()
    equal((node(texts[0]), node(gid)), (a0, g0), "and is one undo step")

    ok("apply", stdin=json.dumps({"entities": [{"id": gid, "text": "renamed"}]}))
    equal(node(gid)["label"], "renamed", "text is a group's label")
    ok("apply", stdin=json.dumps({"entities": [{"id": gid, "text": "ignored", "label": "explicit"}]}))
    equal(node(gid)["label"], "explicit", "an explicit label wins")
    ok("update", gid, "--color", "4")
    equal((node(gid)["color"], node(gid)["groupColor"]), ("4", "4"), "a group's colour")


@case
def apply_lays_out_by_directive_and_upsert_still_works():
    a, b, c = fresh("Layouts", notes=True)
    made = ok("apply", stdin=json.dumps({
        "entities": [{"kind": "text", "text": f"n{i}"} for i in range(4)],
        "layout": {"kind": "grid", "cols": 2, "gap": "xs", "originX": 0, "originY": 600},
    }))["created"]
    at = [(node(i)["x"], node(i)["y"]) for i in made]
    equal(at, [(0, 600), (220, 600), (0, 820), (220, 820)], "a 2-column grid at the origin")

    ok("apply", stdin=json.dumps({
        "entities": [{"id": c}, {"id": a}, {"id": b}],
        "layout": {"kind": "row", "gap": 20},
    }))
    equal([node(i)["x"] for i in (c, a, b)], [0, 220, 440], "existing entities rearranged")

    ran = cli("upsert", "--json", stdin=json.dumps({
        "layout": {"kind": "column", "near": a, "gap": 20},
        "items": [{"kind": "text", "text": "below", "canvasX": 999}],
    }))
    below = ran.json()["created"][0]
    equal((node(below)["x"], node(below)["y"]), (node(a)["x"], node(a)["y"] + 220), "near a, below it")
    check("canvasX/canvasY ignored" in ran.err, "a position under a directive is warned about")
    plain = ok("upsert", "--json", "--layout", "column", stdin=json.dumps([
        {"kind": "text", "text": "x"}, {"kind": "text", "text": "y"}]))
    xs = [node(i)["x"] for i in plain["created"]]
    equal(xs[0], xs[1], "--layout column stacks them")
    refused("usage: specular upsert --json", "upsert")
    refused("upsert: expected an array of items or { layout, items }", "upsert", "--json", stdin="{}")
    refused("upsert: layout.cols: expected positive integer", "upsert", "--json",
            stdin=json.dumps({"layout": {"kind": "grid", "cols": 0}, "items": []}))


# --- arrange and connect -------------------------------------------------------


@case
def link_group_auto_layout_arrange_and_focus():
    a, b, c = fresh("Arranging", notes=True)
    edge = ok("link", a, b, "--label", "about")["edgeIds"]
    equal(len(edge), 1, "link")
    equal(ok("canvas")["edges"][0]["label"], "about", "the edge's label")
    piped = ok("link", stdin=json.dumps([{"fromEntityId": b, "toEntityId": c}]))["edgeIds"]
    equal(len(piped), 1, "link from stdin")
    refused("usage: specular link", "link", a)
    equal(ok("unlink", *edge, *piped)["deletedEdgeIds"], edge + piped, "unlink")
    equal(ok("unlink", a)["deletedEdgeIds"], [], "unlink leaves an entity alone")
    check(node(a) is not None, "still there")

    group = ok("group", a, b)
    equal(node(group["id"])["label"], "Group", "a group with no label")
    equal(ok("ungroup", group["id"])["entityIds"], [a, b], "ungroup")
    refused("usage: specular ungroup", "ungroup")

    managed = ok("auto-layout", a, b, c, "--gap", "40", "--label", "Row")
    equal((managed["layoutMode"], managed["managedLayout"], managed["layoutGap"]), ("row", True, 40), "auto-layout")
    equal([node(i)["x"] for i in (a, b, c)], [0, 240, 480], "packed at the gap")
    ok("update", managed["id"], "--gap", "20")
    equal([node(i)["x"] for i in (a, b, c)], [0, 220, 440], "update --gap reflows it")
    undo()
    undo()
    equal([node(i)["x"] for i in (a, b, c)], [0, 300, 600], "two undo steps back")
    refused("usage: specular auto-layout", "auto-layout")

    equal(ok("arrange", "row", c, a, b, "--gap", "20"), {"changed": True}, "arrange --gap")
    equal([node(i)["x"] for i in (a, b, c)], [0, 220, 440], "packed in reading order")
    ok("arrange", "column", a, b, c, "--gap", "m")
    equal({node(i)["x"] for i in (a, b, c)}, {0}, "a column")
    refused("usage: specular arrange <row|column|grid>", "arrange", "pile")
    http("/selection/deselect")
    equal(ok("arrange", "row"), {"changed": False}, "no ids and nothing selected")

    focused = ok("focus", a)
    check(focused.get("ok", True), f"focus: {focused}")
    refused("usage: specular focus", "focus")


@case
def placement_selection_and_breakpoints():
    fresh("Breakpoints")
    spot = ok("find-placement", "--width", "300", "--height", "200")
    check({"canvasX", "canvasY", "reason"} <= set(spot), f"find-placement: {spot}")
    equal(ok("selection"), {}, "nothing selected")
    refused("No page specified and nothing is selected.", "snapshot")

    done = ok("breakpoints", "https://example.com/shop", "--no-focus")
    equal(done["resolvedPresets"], ["iPhone 16", "iPad mini", "Desktop"], "the default presets")
    pages = done["pageIds"]
    all_nodes = nodes()
    equal({all_nodes[p]["url"] for p in pages}, {"https://example.com/shop"}, "one url")
    equal(all_nodes[done["groupId"]]["label"], "Breakpoints: example.com/shop", "group label")
    equal(len(done["edgeIds"]), 2, "the pages are linked in a row")
    named = ok("breakpoints", "https://example.com/x", "--presets", "Desktop", "--label", "Wide")
    equal((named["resolvedPresets"], all_nodes.get(named["groupId"], node(named["groupId"]))["label"]),
          (["Desktop"], "Wide"), "named presets and label")
    refused("usage: specular breakpoints <url>", "breakpoints")
    undo()
    undo()
    equal(nodes(), {}, "each breakpoints run is one undo step")
    saved("Breakpoints", lambda d: not d.get("nodes"), "the empty canvas")


# --- comments -----------------------------------------------------------------


@case
def comments_are_made_answered_listed_and_read():
    a, b, _c = fresh("Comments", notes=True)
    made = ok("annotate", "tighten", "this")
    cid = made["id"]
    check(cid.startswith("ann_"), cid)
    equal((made["text"], made["author"], made["status"], made["anchor"]["type"]),
          ("tighten this", "agent", "pending", "canvas"), "annotate")
    refused("usage: specular annotate <text>", "annotate")

    listed = ok("annotations")["annotations"]
    equal([n["id"] for n in listed], [cid], "listed while unresolved")
    check("metadata" not in listed[0] or "summary" not in listed[0]["metadata"], "a point has no summary")
    equal(ok("ack", cid)["status"], "acknowledged", "ack")
    equal(ok("reply", cid, "on", "it")["replies"][0]["text"], "on it", "reply")
    refused("usage: specular reply", "reply", cid)
    equal(ok("dismiss", cid, "--reason", "dup")["metadata"], {"dismissReason": "dup"}, "dismiss")
    equal(ok("annotations")["annotations"], [], "a dismissed comment is resolved")
    equal(len(ok("annotations", "--status", "dismissed")["annotations"]), 1, "--status")
    equal(len(ok("annotations", "--all")["annotations"]), 1, "--all")
    equal(ok("resolve", cid)["status"], "resolved", "resolve")
    refused("usage: specular ack", "ack")

    region = ok("annotate-selection", "compare", "these", "--ids", f"{a},{b}")
    equal(region["selectionEntityIds"], [a, b], "annotate-selection")
    equal(region["anchor"]["type"], "region", "a region")
    stub = [n for n in ok("annotations")["annotations"] if n["id"] == region["id"]][0]
    equal(stub["metadata"]["summary"]["type"], "region", "the list summarises a region")
    detail = cli("annotation", region["id"])
    body = json.loads(detail.out.split("\n}\n")[0] + "\n}")
    equal(body["text"], "compare these", "annotation detail")
    equal([m["text"] for m in body["selection"]["members"]], ["one", "two"], "its members")
    check("regionScreenshot" not in body.get("metadata", {}), "the picture is not in the JSON")
    lines = detail.out.strip().splitlines()
    if "(image: use Read(" in lines[-1]:
        check(os.path.exists(lines[-2]), f"the picture was saved: {lines[-2]}")
    plain = cli("annotation", region["id"], "--no-screenshot")
    check("(image:" not in plain.out, "--no-screenshot")
    refused("usage: specular annotation <id>", "annotation")
    refused("ann_nope", "annotation", "ann_nope")

    page = ok("add", "page", "https://example.com/a/", "--at", "0,600")["created"][0]
    on_page = ok("annotate", "here", "--page-id", page)
    equal(on_page["anchor"]["type"], "page", "--page-id")
    by_page = ok("annotations", "--page-id", page)["annotations"]
    equal([n["id"] for n in by_page], [on_page["id"]], "listed by page")
    equal(by_page[0]["pageAnchor"]["pageUrl"], "https://example.com/a/", "with its page")
    equal(len(ok("annotations", "--url", "https://example.com/a")["annotations"]), 1, "by address")
    saved("Comments", lambda d: any(n.get("id") == on_page["id"] for n in
                                    d.get("specular", {}).get("annotations", []))
          or on_page["id"] in json.dumps(d), "the comments")


# --- the command registry ----------------------------------------------------


@case
def commands_lists_the_registry_and_run_runs_one_by_name():
    a, b, _c = fresh("Commands", notes=True)
    listed = {c["name"]: c for c in ok("commands")["commands"]}
    check({"edit.undo", "tool.set", "control.press"} <= set(listed), f"commands: {sorted(listed)}")
    equal(listed["tool.set"]["args"].startswith("{tool:"), True, "tool.set's args")
    check(listed["edit.undo"]["about"], "every command says what it does")

    equal(ok("run", "edit.select", json.dumps({"ids": [a, b]})), {"ok": True, "name": "edit.select"}, "run")
    x = node(b)["x"]
    ok("run", "edit.nudge", '{"dx": 10, "dy": 0}')
    equal(node(b)["x"], x + 10, "run with arguments")
    ok("run", "edit.undo")
    equal(node(b)["x"], x, "a command run by name is one undo step")
    refused("did you mean edit.undo", "run", "edit.undoo")
    ok("run", "edit.redo")
    equal(node(b)["x"], x + 10, "and redone")
    refused("cannot run now", "run", "edit.redo")
    refused("`dx` is a number", "run", "edit.nudge")
    refused("not JSON", "run", "edit.nudge", "{dx")
    refused("usage: specular run", "run")
    refused("the window's own", "run", "app.quit")

    # A name no control has and no mod marks is refused, exit 1, with the
    # controls there are. Whether a click was delivered is not seen here:
    # delivery is asynchronous and logs nothing when it lands.
    missing = refused("no control `nosuch.mark` is shown; these are: ", "run", "control.press", '{"id":"nosuch.mark"}')
    check("tool.select" in missing.err, f"the refusal lists the controls: {missing.err}")



@case
def state_reads_the_keyed_state_and_ui_toggle_moves_it():
    fresh("State", notes=True)
    every = ok("state")
    for key in ("panels/toolbar", "panels/dock", "panels/strip", "theme", "settings", "keys", "layout"):
        check(key in every, f"state has {key}: {sorted(every)}")
    toolbar = ok("state", "panels/toolbar")
    check("zoom" in json.dumps(toolbar), "the zoom readout is named")
    check("%" not in json.dumps(toolbar["sections"]), "and carries no camera value")
    check(any(k["command"] == "ui.reset" and k.get("fixed") for k in ok("state", "keys")), "the reset key")
    equal(ok("state", "layout")["hidden"], [], "nothing hidden")
    ok("run", "ui.toggle", '{"id": "toolbar"}')
    equal(ok("state", "layout")["hidden"], ["toolbar"], "ui.toggle hides a region")
    ok("run", "ui.reset")
    equal(ok("state", "layout")["hidden"], [], "ui.reset shows it again")
    refused("no state key `nope`", "state", "nope")


@case
def mod_verbs_read_the_mods_and_check_one():
    fresh("Mods", notes=True)
    equal(ok("mod", "state", "panels/toolbar"), ok("state", "panels/toolbar"), "mod state is state")
    refused("no state key `nope`", "mod", "state", "nope")
    stats = ok("mod", "stats")
    check(isinstance(stats.get("mods"), list), f"mod stats lists the mods: {stats}")
    for entry in stats["mods"]:
        for field in ("id", "renders", "meanMs", "slowestMs", "reads"):
            check(field in entry, f"a mod's stats have {field}: {entry}")
    refused("usage: specular mod", "mod")

    work = scratch_folder()
    fixture = os.path.join(work, "state.json")
    with open(fixture, "w") as f:
        f.write(cli("state").out)
    good = os.path.join(work, "hello")
    os.makedirs(good)
    with open(os.path.join(good, "mod.json"), "w") as f:
        json.dump({"api": 1, "title": "Hello", "place": "dock"}, f)
    with open(os.path.join(good, "main.js"), "w") as f:
        f.write(
            'import { View, div } from "gpui-kit";\n'
            'import { state } from "specular";\n'
            'export default class Hello extends View {\n'
            '  render() { console.log("rendered"); return div().id("hello").child(state("theme").appearance); }\n'
            "}\n"
        )
    ran = cli("mod", "check", good, "--state", fixture)
    check('"hello"' in ran.out, f"mod check prints the tree with ids:\n{ran.out}")
    check("rendered" in ran.out, f"and the console:\n{ran.out}")
    check(not os.path.exists(good + ".error"), "a good mod leaves no error file")
    with open(os.path.join(good, "main.js"), "w") as f:
        f.write("export default class {\n")
    cli("mod", "check", good, code=1)
    check(os.path.exists(good + ".error"), "a broken mod gets <name>.error")


@case
def mod_clone_writes_only_where_it_is_sure():
    import shutil

    # Every write and delete below is under the run's scratch folder. The
    # app must say its mods are there before anything is touched.
    run_dir = RUN_DIR
    scratch = os.path.realpath(os.environ["SPECULAR_NATIVE_CONFIG_DIR"])
    check(scratch.startswith(run_dir + os.sep), f"the scratch config {scratch} is in the run folder {run_dir}")
    folder = ok("mod", "stats").get("folder")
    check(isinstance(folder, str) and os.path.isabs(folder), f"mod stats names an absolute mods folder: {folder!r}")
    check(
        os.path.realpath(folder) == os.path.join(scratch, "mods"),
        f"the app's mods folder {folder} is the run's scratch config {scratch}; the case stops here",
    )
    check(os.path.isdir(os.path.join(folder, "tabs")), f"the shipped mods are in {folder}")
    home = os.path.dirname(folder)
    custom = os.path.join(home, "layouts", "custom.json")
    custom_error = custom[: -len(".json")] + ".error"
    clones = {name: os.path.join(folder, name) for name in ("e2e-toast", "e2e-refused", "e2e-stale", "e2e-tabs")}
    for path in [*clones.values(), custom, custom_error]:
        check(not os.path.exists(path), f"{path} is there before the case; the case stops here")

    # What this case made, the only things it removes: each path was
    # checked absent above and is recorded once a step has made it. That a
    # path there after the step is the step's own rests on the folder being
    # private: run.sh makes the config folder new for this run (mktemp),
    # the check above found the app using it, and nothing but this app and
    # this case writes there.
    created = []
    work = scratch_folder()
    shown = ok("state", "layout")["name"]

    def making(path, step):
        """Runs `step`, then records `path` if the step made it."""
        try:
            return step()
        finally:
            if os.path.lexists(path) and path not in created:
                created.append(path)

    def write_json(path, value):
        with open(path, "w") as f:
            json.dump(value, f)

    def show_custom():
        for _ in range(25):
            cli("run", "layout.switch", json.dumps({"name": "custom"}), code=None)
            if ok("state", "layout")["name"] == "custom":
                return
            time.sleep(0.2)
        raise Failed("the app never showed the custom layout")

    def binds(name):
        return f'"mod": "{name}"' in json.dumps(ok("state", "layout")["file"])

    try:
        # With the environment naming nothing, the running app's folder.
        unset = {"SPECULAR_NATIVE_CONFIG_DIR": "", "HOME": os.path.join(work, "home")}
        ran = making(clones["e2e-toast"], lambda: cli("mod", "clone", "toast", "e2e-toast", env=unset))
        equal(ran.out.splitlines()[0], clones["e2e-toast"], "with the environment unset")
        with open(os.path.join(clones["e2e-toast"], "mod.json")) as f:
            equal(json.load(f).get("cloned_from"), "toast", "the clone is marked")
        check(not os.path.exists(unset["HOME"]), "nothing under the HOME the CLI would fall back to")

        # Another folder in the environment while an app runs: which one is
        # meant is unknown, so nothing is written anywhere.
        elsewhere = os.path.join(work, "elsewhere")
        os.makedirs(elsewhere)
        named = {"SPECULAR_NATIVE_CONFIG_DIR": elsewhere}
        ran = making(
            clones["e2e-refused"],
            lambda: refused("Nothing was written", "mod", "clone", "tabs", "e2e-refused", "--use", env=named),
        )
        check(home in ran.err and elsewhere in ran.err, f"it names both folders:\n{ran.err}")
        check("Unset SPECULAR_NATIVE_CONFIG_DIR" in ran.err, f"and how to choose:\n{ran.err}")
        check(not os.path.exists(clones["e2e-refused"]), "no clone in the app's folder")
        check(not os.path.exists(custom), "no custom layout in the app's folder")
        equal(os.listdir(elsewhere), [], "nothing in the folder the environment named")

        # A `custom` the app shows but can no longer read stays shown as it
        # was; --use refuses before writing, as the app could not read the
        # layout it would write either.
        with open(os.path.join(home, "themes", "default", "layout.json")) as f:
            shipped = json.load(f)
        making(custom, lambda: write_json(custom, shipped))
        show_custom()
        write_json(custom, dict(shipped, type="nope"))  # the CLI reads it, the app does not

        def wait_for_error():
            for _ in range(25):
                if os.path.exists(custom_error):
                    return
                time.sleep(0.2)

        making(custom_error, wait_for_error)
        check(os.path.exists(custom_error), "the app wrote custom.error beside the unreadable layout")
        ran = making(
            clones["e2e-stale"],
            lambda: refused("The app cannot read", "mod", "clone", "tabs", "e2e-stale", "--use", env=unset),
        )
        check("now shows" not in ran.out, f"no claim it switched:\n{ran.out}")
        check(not os.path.exists(clones["e2e-stale"]), "no clone is written")
        check(not binds("e2e-stale"), "the app shows the stale layout")

        # A custom layout the app reads is shown with the clone in it.
        os.remove(custom)
        os.remove(custom_error)
        ran = making(clones["e2e-tabs"], lambda: cli("mod", "clone", "tabs", "e2e-tabs", "--use", env=unset))
        check("The app now shows the `custom` layout with `e2e-tabs`" in ran.out, f"--use read the switch back:\n{ran.out}")
        equal(ok("state", "layout")["name"], "custom", "the app shows it")
        check(binds("e2e-tabs"), "with the clone in it")

        # With no app to ask, the environment's folder is the one.
        alone = dict(named, SPECULAR_DISCOVERY_FILE=os.path.join(work, "none.json"))
        shutil.copytree(os.path.join(folder, "tabs"), os.path.join(elsewhere, "mods", "tabs"))
        os.makedirs(os.path.join(elsewhere, "themes", "default"))
        shutil.copy(os.path.join(home, "themes", "default", "layout.json"), os.path.join(elsewhere, "themes", "default"))
        os.makedirs(os.path.join(elsewhere, "layouts"))
        ran = cli("mod", "clone", "tabs", "--use", env=alone)
        check(os.path.isdir(os.path.join(elsewhere, "mods", "my-tabs")), "the clone is in the named folder")
        check(not os.path.exists(os.path.join(folder, "my-tabs")), "and not in the app's")
        check("The app is not running" in ran.out, f"and it says the app was not switched:\n{ran.out}")
    finally:
        cli("run", "layout.switch", json.dumps({"name": shown}), code=None)
        for path in reversed(created):
            if os.path.isdir(path):
                shutil.rmtree(path)
            elif os.path.exists(path):
                os.remove(path)
        shutil.rmtree(work, ignore_errors=True)


@case
def skill_prints_the_mod_manual():
    manual = cli("--skill").out
    check(manual.startswith("# specular mods"), f"--skill prints the manual:\n{manual[:200]}")
    check("specular mod check" in manual, "with the check step")


@case
def shot_saves_the_canvas_as_a_png():
    fresh("Shot", notes=True)
    path = os.path.join(scratch_folder(), "canvas.png")
    shot = ok("shot", path)
    equal(shot.get("path"), path, "shot prints where it wrote")
    check(shot.get("width", 0) > 0 and shot.get("height", 0) > 0, f"and the size: {shot}")
    with open(path, "rb") as f:
        equal(f.read(8), b"\x89PNG\r\n\x1a\n", "the file is a PNG")


# --- browse verbs with no page ------------------------------------------------


@case
def browse_verbs_refuse_what_they_cannot_drive():
    a, _b, _c = fresh("Browse", notes=True)
    refused("open: blocked", "open", "https://example.com", "-f", a)
    refused("close: blocked", "close", "-f", a)
    refused("usage: specular click <ref>", "click")
    refused("usage: specular fill <ref> <text>", "fill", "@e1")
    refused("usage: specular select <ref> <value>", "select", "@e1")
    refused("not found", "snapshot", "-i", "-f", "page_nope")


def write_png(path, width, height):
    import struct
    import zlib

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    rows = b"".join(b"\x00" + b"\x30\x80\xd0" * width for _ in range(height))
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(png)


def main():
    passed, failed = 0, []
    for fn in CASES:
        if ONLY and fn.__name__ not in ONLY:
            continue
        try:
            fn()
            print(f"PASS {fn.__name__}", flush=True)
            passed += 1
        except Exception as error:  # noqa: BLE001 - every failure is reported the same way
            detail = str(error) if isinstance(error, Failed) else traceback.format_exc()
            print(f"FAIL {fn.__name__}\n  " + detail.replace("\n", "\n  "), flush=True)
            failed.append(fn.__name__)
        finally:
            # The next case starts from the canvas the space opened with.
            try:
                ok("tab", "switch", "Home")
            except Failed:
                pass
    print(f"{passed} passed, {len(failed)} failed")
    sys.exit(1 if failed else 0)


main()
