"""Task 5's geometry and file reads, for evaluate_task5.sh.

    shapes.py side PATH_DATA          -> left | right | none
    shapes.py sides CANVAS ID...      -> one "ID SIDE PATH" line per id
    shapes.py custom CANVAS           -> JSON {id: customShape} of the file
    shapes.py pick CONFIG BASECONFIG  -> the new shape's <mod>/<shape>, or nothing
"""
import json
import os
import re
import sys


def points(path):
    """Every point an outline names (ends and control points), absolute."""
    tokens = re.findall(r"[MLHVQCZmlhvqcz]|-?\d*\.?\d+(?:e-?\d+)?", path)
    out, i, cmd = [], 0, None
    x = y = 0.0
    start = (0.0, 0.0)
    arity = {"M": 2, "L": 2, "H": 1, "V": 1, "Q": 4, "C": 6, "Z": 0}
    while i < len(tokens):
        t = tokens[i]
        if t.isalpha():
            cmd = t
            i += 1
            if cmd in "Zz":
                x, y = start
                continue
        if cmd is None:
            raise ValueError("path data starts without a command")
        n = arity[cmd.upper()]
        args = [float(v) for v in tokens[i:i + n]]
        if len(args) < n:
            raise ValueError("path data ends inside a command")
        i += n
        rel = cmd.islower()
        up = cmd.upper()
        if up == "H":
            x = args[0] + (x if rel else 0)
        elif up == "V":
            y = args[0] + (y if rel else 0)
        else:
            pairs = [(args[k], args[k + 1]) for k in range(0, n, 2)]
            for px, py in pairs:
                ax, ay = (px + x, py + y) if rel else (px, py)
                out.append((ax, ay))
            x, y = (pairs[-1][0] + x, pairs[-1][1] + y) if rel else pairs[-1]
            if up == "M":
                start = (x, y)
                # A move's further pairs are lines.
                cmd = "l" if rel else "L"
            continue
        out.append((x, y))
    return out


def side(path):
    """Which side the tail is on: the lowest point(s) of the outline, when
    they sit together (a tail's tip), left or right of the middle."""
    pts = points(path)
    if not pts:
        return "none"
    low = max(p[1] for p in pts)
    tip = [p for p in pts if abs(p[1] - low) < 0.5]
    xs = [p[0] for p in tip]
    if max(xs) - min(xs) > 30:
        return "none"  # a flat bottom edge, not a tail
    mid = sum(xs) / len(xs)
    if mid < 45:
        return "left"
    if mid > 55:
        return "right"
    return "none"


def custom(canvas):
    doc = json.load(open(canvas))
    return {n["id"]: (n.get("specular") or {}).get("customShape")
            for n in doc.get("nodes", [])}


def manifests(config):
    root = os.path.join(config, "mods")
    out = {}
    if not os.path.isdir(root):
        return out
    for name in sorted(os.listdir(root)):
        f = os.path.join(root, name, "mod.json")
        if os.path.isfile(f):
            try:
                out[name] = json.load(open(f))
            except ValueError:
                out[name] = None
    return out


def pick(config, base):
    """The shape the submission added: in a mod that is new or whose
    manifest changed, preferring a bubble-like name."""
    now, before = manifests(config), manifests(base)
    found = []
    for name, m in now.items():
        if not m or before.get(name) == m:
            continue
        for s in m.get("shapes") or []:
            found.append((f"{name}/{s.get('name')}", f"{s.get('name')} {s.get('title')}"))
    found.sort(key=lambda f: 0 if re.search(r"bubble|speech|callout", f[1], re.I) else 1)
    return found[0][0] if found else ""


def main(argv):
    what = argv[1]
    if what == "side":
        print(side(argv[2]))
    elif what == "sides":
        shapes = custom(argv[2])
        for i in argv[3:]:
            c = shapes.get(i)
            p = c.get("path") if c else None
            print(i, side(p) if p else "missing", json.dumps(p))
    elif what == "custom":
        print(json.dumps(custom(argv[2]), sort_keys=True))
    elif what == "pick":
        print(pick(argv[2], argv[3]))
    else:
        raise SystemExit(f"unknown {what}")


if __name__ == "__main__":
    main(sys.argv)
