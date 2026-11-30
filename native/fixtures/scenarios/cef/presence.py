#!/usr/bin/env python3
"""The cases of presence.sh. Each verb that sends input is run as an agent
and checked four ways: (a) the verb worked and the page got the input,
(b) the app logged one held act of the right kind at the element's centre
in the page's viewport, (c) the page's first event of the gesture came no
earlier than the hold's release, (d) no hold outlived the ceiling.

CASES=pointer,keys names the cases to run (all by default).
"""

import json
import os
import sys
import time

import presence_lib as lib
from presence_lib import PAUSE_S, cli, centre, clear, evaluate, first, near, rect, session
from presence_more import case_ceiling, case_no_session, case_stress, case_two_agents

R = lib.Report()
LOGS = lib.Log()
A = session("a")
GAPS = {"release to the next input of a click": [], "between characters of type": []}


def fmt(point):
    return "none" if point is None else f"({point[0]:.0f}, {point[1]:.0f})"


def run(who, args, page="pa"):
    """Runs one verb from a pause, and returns its exit, output, the log
    it left and what the page recorded."""
    time.sleep(PAUSE_S)
    clear(page)
    mark = LOGS.mark()
    status, out = cli(who, *args, page=page)
    time.sleep(0.3)
    window = LOGS.since(mark)
    R.timing(window, {who})
    return status, out, window, lib.page_log(page)


def gesture(name, args, *, target, kind, events, starts, selector=None, point=None,
            page="pa", trusted=None, who=A, held_count=1):
    """One verb that sends input, checked (a) to (d)."""
    status, out, window, got = run(who, args, page)
    want = point or centre(rect(selector, page))
    seen = [event["t"] for event in got if event["id"] == target]
    R.check(f"{name}: (a) the verb worked and the page got {'/'.join(events)}",
            status == 0 and all(kind_ in seen for kind_ in events),
            f"exit {status}, {target} saw {seen[:8]}" + ("" if status == 0 else f": {out[-300:]}"))
    held = window.held(who)
    act = held[0] if held else None
    acts = [(a.kind, a.x, a.y, a.ticket) for a in window.of(who)][:5]
    R.check(f"{name}: (b) {held_count} held {kind} act at the element's centre",
            len(held) == held_count and act.kind == kind and near((act.x, act.y), want),
            f"acts {acts}, centre {fmt(want)}")
    if act is not None:
        gone = window.gone.get(act.ticket)
        event = first(got, starts, target, trusted)
        late = None if gone is None or event is None else event["at"] - gone
        R.check(f"{name}: (c) the page's first {'/'.join(sorted(starts))} came after the release",
                late is not None and late >= -1, f"{late:+.1f} ms" if late is not None else
                f"release {gone}, event {event}")
        early = [e["t"] for e in got if gone is not None and e["at"] + 1 < gone]
        if early:
            R.note(f"{name}: before the release the page already had {early} (script, not input)")
        after = [s for s in window.inputs(who) if gone is not None and s.at > gone]
        if after and kind == "Press":
            GAPS["release to the next input of a click"].append(after[0].at - gone)
    holds = [window.hold_ms(a) for a in held]
    R.check(f"{name}: (d) no hold past the ceiling",
            all(h is not None and h <= lib.CEILING_MS + lib.SLACK_MS for h in holds)
            and not window.ceilings, f"holds {[round(h) for h in holds if h is not None]} ms")
    return window, got


def no_acts(name, args, check=None, page="pa"):
    """A verb that must send no input the cursor shows."""
    status, out, window, got = run(A, args, page)
    acts = window.of(A)
    R.check(f"{name}: works and logs no act", status == 0 and not acts,
            f"exit {status}, acts {[(a.kind, a.x, a.y) for a in acts]}"
            + ("" if status == 0 else f": {out[-300:]}"))
    if check:
        value, want = check
        R.check(f"{name}: the value is set", value() == want, f"{value()!r}")
    return window, got


def case_pointer():
    clicks = ["mousedown", "mouseup", "click"]
    starts = {"mousemove", "mousedown"}
    gesture("click", ["click", "#btn"], selector="#btn", target="btn", kind="Press",
            events=clicks, starts=starts)
    gesture("click --button right", ["click", "#btn", "--button", "right"], selector="#btn",
            target="btn", kind="Press", events=["contextmenu"], starts=starts)
    gesture("dblclick", ["dblclick", "#btn"], selector="#btn", target="btn", kind="Press",
            events=["dblclick"], starts=starts)
    gesture("hover", ["hover", "#hover"], selector="#hover", target="hover", kind="Press",
            events=["mousemove"], starts=starts)
    gesture("tap", ["tap", "#btn"], selector="#btn", target="btn", kind="Press",
            events=["touchstart", "click"], starts={"touchstart"})
    for verb, want in [("check", True), ("uncheck", False)]:
        gesture(verb, [verb, "#chk"], selector="#chk", target="chk", kind="Press",
                events=["click"], starts=starts)
        R.check(f"{verb}: the box is {'checked' if want else 'clear'}",
                lib.value("#chk", what="checked") is want)

    no_acts("scrollintoview", ["scrollintoview", "#far"])
    window, _ = gesture("click after scrollintoview", ["click", "#far"], selector="#far",
                        target="far", kind="Press", events=clicks, starts=starts)
    scrolled = evaluate("JSON.stringify(scrollY)")
    held = window.held(A)
    R.check("click after scrollintoview: the proxy read the page's scroll",
            scrolled > 2000 and bool(held) and held[0].scroll_y == scrolled,
            f"page scrollY {scrolled}, act scroll {held[0].scroll_y if held else None}")
    cli(A, "shot", os.path.join(os.environ["PRESENCE_OUT"], "far-click.png"))
    evaluate("JSON.stringify(scrollTo(0, 0) || scrollY)")

    gesture("find text click", ["find", "text", "Press me", "click"], selector="#btn",
            target="btn", kind="Press", events=clicks, starts=starts)
    status, out = cli(A, "snapshot", "-i")
    ref = next((line.split("[ref=")[1].split("]")[0] for line in out.splitlines()
                if 'button "Press me"' in line and "[ref=" in line), None)
    R.check("snapshot -i names the button's ref", status == 0 and ref is not None, f"{ref}")
    if ref:
        gesture("click @ref", ["click", f"@{ref}"], selector="#btn", target="btn",
                kind="Press", events=clicks, starts=starts)


def case_keys():
    lib.set_values(["#name", "#area"])
    gesture("fill", ["fill", "#name", "hello"], selector="#name", target="name", kind="Key",
            events=["input"], starts={"input"}, trusted=True)
    R.check("fill: the text is in", lib.value("#name") == "hello")
    text = ("The quick brown fox, 0123456789, jumps over the lazy dog; " * 4)[:210]
    window, _ = gesture("type 210 characters", ["type", "#area", text], selector="#area",
                        target="area", kind="Key", events=["input"], starts={"input"},
                        trusted=True)
    typed = [s.at for s in window.inputs(A) if s.method == "Input.insertText"]
    # The first character waited for the cursor; the gaps after it are the
    # client's own.
    GAPS["between characters of type"] += [b - a for a, b in zip(typed[1:], typed[2:])]
    R.check("type 210 characters: the text is intact",
            lib.value("#area") == text, f"{len(typed)} insertText sent")
    lib.set_values(["#name"])
    gesture("type --delay 60", ["type", "#name", "slow", "--delay", "60"], selector="#name",
            target="name", kind="Key", events=["input"], starts={"input"}, trusted=True)
    R.check("type --delay 60: the text is in", lib.value("#name") == "slow")
    lib.set_values(["#area"])
    cli(A, "click", "#area")
    gesture("press Enter", ["press", "Enter"], selector="#area", target="area", kind="Key",
            events=["keydown"], starts={"keydown"})
    gesture("keyboard type", ["keyboard", "type", "xy"], selector="#area", target="area",
            kind="Key", events=["input"], starts={"input"})
    gesture("keyboard inserttext", ["keyboard", "inserttext", "zz"], selector="#area",
            target="area", kind="Key", events=["input"], starts={"input"})
    R.check("press, keyboard: the text is in", lib.value("#area") == "\nxyzz",
            repr(lib.value("#area")))
    evaluate("JSON.stringify((document.activeElement.blur(), document.activeElement.tagName))")
    status, _, window, got = run(A, ["press", "a"])
    R.check("a key with only the body focused goes at once, with no act",
            status == 0 and not window.of(A) and first(got, {"keydown"}, "BODY") is not None,
            f"acts {[(a.kind, a.ticket) for a in window.of(A)]}")


def case_drag():
    src, dst = centre(rect("#src")), centre(rect("#dst"))
    status, _, window, got = run(A, ["drag", "#src", "#dst"])
    check_drag("drag", status, window, got, src)
    status = 0
    time.sleep(PAUSE_S)
    clear()
    mark = LOGS.mark()
    for step in [["move", src[0], src[1]], ["down"], ["move", 600, 220],
                 ["move", dst[0], dst[1]], ["up"]]:
        code, out = cli(A, "mouse", *[str(word) for word in step])
        status = status or code
    time.sleep(0.3)
    window = LOGS.since(mark)
    R.timing(window, {A})
    check_drag("mouse move/down/move/up", status, window, lib.page_log(), src)


def check_drag(name, status, window, got, src):
    held = window.held(A)
    R.check(f"{name}: (a) worked, and the page got a mouseup on #dst",
            status == 0 and first(got, {"mouseup"}, "dst") is not None, f"exit {status}")
    R.check(f"{name}: (b) the first input is held as a Press at #src",
            bool(held) and held[0].kind == "Press" and near((held[0].x, held[0].y), src),
            f"held {[(a.kind, a.x, a.y, round(window.hold_ms(a) or -1)) for a in held]}")
    # A press after a pause is a gesture of its own; its cursor is there.
    R.check(f"{name}: only the first hold waits for a travel",
            all((window.hold_ms(a) or 0) <= 50 for a in held[1:]),
            f"later holds {[round(window.hold_ms(a) or -1) for a in held[1:]]} ms")
    drags = [a for a in window.of(A) if a.kind == "Drag"]
    R.check(f"{name}: the moves pass as Drag with no ticket",
            bool(drags) and all(a.ticket is None for a in drags), f"{len(drags)} drag acts")
    moves = [(s.params["x"], s.params["y"]) for s in window.inputs(A)
             if s.params.get("type") == "mouseMoved" and s.params.get("buttons")]
    seen = [(e["x"], e["y"]) for e in got if e["t"] == "mousemove"]
    missing = [m for m in moves if not any(near(m, p, 1.0) for p in seen)]
    R.check(f"{name}: the page's mousemoves follow the path sent",
            bool(moves) and not missing, f"{len(moves)} sent, missing {missing[:3]}")
    up = next((s for s in window.inputs(A) if s.params.get("type") == "mouseReleased"), None)
    page_up = first(got, {"mouseup"})
    late = None if up is None or page_up is None else page_up["at"] - up.at
    R.check(f"{name}: the release is never held",
            late is not None and late < 50 and all(a.at < up.at for a in held),
            f"mouseup reached the page {late:+.1f} ms after it was sent" if late is not None
            else "no release")


def case_forms():
    no_acts("select", ["select", "#sel", "green"],
            (lambda: lib.value("#sel"), "green"))
    for selector, value in [("#date", "2024-05-06"), ("#color", "#ff0000"), ("#range", "70")]:
        no_acts(f"fill {selector}", ["fill", selector, value],
                (lambda s=selector: lib.value(s), value))
    starts = {"mousemove", "mousedown"}
    gesture("click the combobox", ["click", "#combo"], selector="#combo", target="combo",
            kind="Press", events=["click"], starts=starts)
    # The list closes on the click, so its option is measured before.
    gesture("click its option", ["click", "#opt-b"], point=centre(rect("#opt-b")),
            target="opt-b", kind="Press", events=["click"], starts=starts)
    R.check("combobox: the option is chosen",
            lib.value("#combo", what="textContent") == "Beta")


def case_reads():
    time.sleep(PAUSE_S)
    mark = LOGS.mark()
    statuses = [cli(A, *args)[0] for args in [["get", "text", "#btn"], ["is", "visible", "#btn"],
                                               ["snapshot", "-i"], ["screenshot"],
                                               ["eval", "1 + 1"]]]
    window = LOGS.since(mark)
    R.check("reads (get text, is visible, snapshot, screenshot, eval): work, no act, no input",
            statuses == [0] * 5 and not window.of(A) and not window.inputs(A),
            f"exits {statuses}, acts {len(window.of(A))}, inputs {len(window.inputs(A))}")


def case_frames():
    for frame in ["same", "cross"]:
        status, out = cli(A, "frame", f"#{frame}")
        if status != 0:
            R.note(f"frame #{frame} before a reload: {lib.content(out)}")
            cli(A, "frame", "main")
            # agent-browser v0.45 knows only the frames of another origin
            # that attach after it connects; a plain Chrome over --cdp is
            # the same. A reload makes the frame attach again.
            cli(A, "reload")
            cli(A, "wait", "--text", "Press me")
            time.sleep(1)
            status, out = cli(A, "frame", f"#{frame}")
        R.check(f"frame #{frame}: agent-browser selects it", status == 0, lib.content(out)[-200:])
        if status != 0:
            continue
        origin = evaluate(f"JSON.stringify(__frameOrigin('{frame}'))")
        inner = {sel: evaluate(f"JSON.stringify(__rect('{sel}'))", who=A)
                 for sel in ["#fbtn", "#finput"]}
        point = {sel: (origin[0] + centre(box)[0], origin[1] + centre(box)[1])
                 for sel, box in inner.items()}
        window, _ = gesture(f"click in the {frame} frame", ["click", "#fbtn"],
                            point=point["#fbtn"], target="fbtn", kind="Press",
                            events=["mousedown", "mouseup", "click"],
                            starts={"mousemove", "mousedown"})
        on = {s.session for s in window.inputs(A) if s.method == "Input.dispatchMouseEvent"}
        R.note(f"{frame} frame: agent-browser sent the click on session(s) {sorted(on)}")
        lib.set_values(["#finput"], who=A)
        gesture(f"fill in the {frame} frame", ["fill", "#finput", f"in {frame}"],
                point=point["#finput"], target="finput", kind="Key", events=["input"],
                starts={"input"}, trusted=True)
        R.check(f"fill in the {frame} frame: the text is in",
                lib.value("#finput", who=A) == f"in {frame}")
        cli(A, "frame", "main")


CASES = {
    "pointer": case_pointer, "keys": case_keys, "drag": case_drag, "forms": case_forms,
    "reads": case_reads, "frames": case_frames,
    "two_agents": lambda: case_two_agents(R, LOGS),
    "stress": lambda: case_stress(R, LOGS, baseline),
    "no_session": lambda: case_no_session(R, LOGS),
    "ceiling": lambda: case_ceiling(R, LOGS),
}

if __name__ == "__main__":
    wanted = [name for name in os.environ.get("CASES", "").split(",") if name] or list(CASES)
    status, out = cli(A, "wait", "--text", "Press me")
    if status != 0:
        print(f"the page did not load: {out}")
        sys.exit(2)
    lib.cli(A, "wait", "--text", "Other", page="pb")
    time.sleep(1)
    baseline = set(LOGS.since(0).errors)
    for name in wanted:
        print(f"== {name}", flush=True)
        try:
            CASES[name]()
        except Exception as error:  # a case that cannot go on fails, and the rest run
            R.check(f"{name}: ran to the end", False, repr(error)[:300])
    numbers = R.summary()
    numbers.update({gap: lib.spread(values) for gap, values in GAPS.items()})
    print("== timing (ms)")
    for what, spread in numbers.items():
        print(f"   {what}: {spread}")
    with open(os.path.join(os.environ["PRESENCE_OUT"], "timing.json"), "w") as out:
        json.dump(numbers, out, indent=2)
    print(f"{R.passed} passed, {len(R.failed)} failed")
    for name in R.failed:
        print(f"   FAIL {name}")
    sys.exit(1 if R.failed else 0)
