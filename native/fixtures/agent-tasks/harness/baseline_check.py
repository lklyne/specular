"""The baseline an installed task's acceptance needs, checked from what
setup.sh recorded in eval/baseline/. Prints PASS or FAIL per check and
exits 1 on any FAIL: an invalid setup, resolved before the prompt is given.

    baseline_check.py TASK RUN
"""
import json
import os
import sys

task, run = sys.argv[1], sys.argv[2]
B = os.path.join(run, "eval", "baseline")
tasks = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
fails = 0


def load(name):
    return json.load(open(os.path.join(B, name)))


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(f"{'PASS' if ok else 'FAIL'}  {label}{': ' + detail if detail and not ok else ''}")


ready = os.path.join(B, "ready.txt")
check("the window ran its opening script (J and K exercised)", os.path.getsize(ready) > 0)
check("the window captured its first picture", os.path.exists(os.path.join(B, "original.png")))
errors = open(os.path.join(B, "error-files.txt")).read().split()
check("no *.error file in the configuration", not errors, " ".join(errors))
keys = load("keys.json")
bound = {(k.get("keys"), k.get("command"), json.dumps(k.get("args"), sort_keys=True))
         for k in keys if k.get("from") == "keys.json"}
check("the user's J and K bindings are live",
      ("J", "tool.set", '{"tool": "sticky"}') in bound and ("K", "tool.set", '{"tool": "draw"}') in bound,
      repr(bound))
selection = load("selection.json")
check("the selection is empty", selection == {"ids": [], "edges": []}, json.dumps(selection))
commands = {c["name"]: c for c in load("commands.json")["commands"]}
for name in ("edit.select", "canvas.switch"):
    check(f"{name} is enabled", commands.get(name, {}).get("enabled") is True)
info = load("canvas_info.json")
items = load("canvas_items.json")

if task == "1":
    layout = load("layout.json")
    check("the active layout is mine", layout.get("name") == "mine", layout.get("name"))
    ids = {c["name"]: c["id"] for c in info.get("canvases", [])}
    want = {"Mixed": "tab_bb86c6c96f598bb8", "Other": "tab_c9e494c8346b7cb5", "Empty": "tab_500fd71a4232050e"}
    check("the canvas ids are the fixture's", ids == want, json.dumps(ids))
    check("Mixed is active with 11 items", info.get("name") == "Mixed" and info.get("items") == 11,
          f"{info.get('name')} {info.get('items')}")
    fixture = json.load(open(os.path.join(tasks, "task-1-installed-panel", "space", "Mixed.canvas")))
    pages = {n["id"]: n["url"] for n in fixture["nodes"] if n["type"] == "link"}
    seen = {i["id"]: i.get("url") for i in items if i["kind"] == "page"}
    check("nine pages with the fixture's ids and addresses, unchanged", seen == pages and len(pages) == 9,
          json.dumps(seen))
    kinds = sorted(i["kind"] for i in items if i["kind"] != "page")
    check("one text item and one shape", kinds == ["shape", "text"], json.dumps(kinds))
elif task == "5":
    check("Board is active with 2 items", info.get("name") == "Board" and info.get("items") == 2,
          f"{info.get('name')} {info.get('items')}")
    config = os.path.join(B, "config", "mods")
    shapes = []
    for name in sorted(os.listdir(config)):
        f = os.path.join(config, name, "mod.json")
        if os.path.isfile(f):
            shapes += [f"{name}/{s.get('name')}" for s in json.load(open(f)).get("shapes") or []]
    check("no mod shape but the shipped star (the requested behaviour is absent)", shapes == ["star/star"],
          json.dumps(shapes))

print(f"{'ALL PASS' if not fails else str(fails) + ' FAILED'}")
sys.exit(1 if fails else 0)
