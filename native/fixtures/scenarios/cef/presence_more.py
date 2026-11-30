"""The cases of presence.sh with more than one agent, or none: two agents
on one page, the stress run, a caller with no session, and the ceiling.
"""

import json
import os
import re
import subprocess
import time
import urllib.request
from concurrent.futures import ThreadPoolExecutor

import presence_lib as lib
from presence_lib import PAUSE_S, cli, clear, page_log, session



def agents_now():
    _, out = cli(lib.READER, "state", "agents")
    try:
        return [agent["id"] for agent in json.loads(out)["agents"]]
    except (ValueError, KeyError):
        return []


def clicks_on(got, target):
    return sum(1 for event in got if event["t"] == "click" and event["id"] == target)


def pairs_whole(got):
    """Whether every mousedown is followed by its own mouseup, on the same
    target, before the next mousedown: no two clicks interleaved."""
    down = None
    for event in got:
        if event["t"] == "mousedown":
            if down is not None:
                return False
            down = event["id"]
        elif event["t"] == "mouseup":
            if down != event["id"]:
                return False
            down = None
    return True


def case_two_agents(R, logs):
    one, two = session("b1"), session("b2")
    time.sleep(PAUSE_S)
    clear()
    mark = logs.mark()
    seen = []

    def clicking(who, target):
        statuses = []
        for n in range(5):
            # Alternating with the field keeps each press a gesture of its own.
            statuses.append(cli(who, "click", target if n % 2 == 0 else target.replace("s", "f"))[0])
            if n == 1:
                seen.append(agents_now())
        return statuses

    with ThreadPoolExecutor(2) as pool:
        runs = [pool.submit(clicking, one, "#s1"), pool.submit(clicking, two, "#s2")]
        statuses = [status for run in runs for status in run.result()]
    time.sleep(0.4)
    window = logs.since(mark)
    R.timing(window, {one, two})
    got = page_log()
    R.check("two agents: every click worked", statuses == [0] * 10, f"exits {statuses}")
    R.check("two agents: each has held acts of its own",
            bool(window.held(one)) and bool(window.held(two)),
            f"{len(window.held(one))} and {len(window.held(two))} held")
    R.check("two agents: state agents lists both",
            any(one in ids and two in ids for ids in seen), f"{seen}")
    counts = {t: clicks_on(got, t) for t in ["s1", "f1", "s2", "f2"]}
    others = sorted({e["id"] for e in got if e["t"] == "click"} - set(counts))
    R.check("two agents: every click reached its own target once",
            counts == {"s1": 3, "f1": 2, "s2": 3, "f2": 2} and not others,
            f"{counts}, elsewhere {others}")
    R.check("two agents: no two clicks interleaved on the page", pairs_whole(got))

    lib.set_values(["#f1", "#f2"])
    with ThreadPoolExecutor(2) as pool:
        fills = [pool.submit(lambda w=w, f=f, t=t: [cli(w, "fill", f, t)[0] for _ in range(3)])
                 for w, f, t in [(one, "#f1", "one"), (two, "#f2", "two")]]
        statuses = [status for fill in fills for status in fill.result()]
    values = [lib.value("#f1"), lib.value("#f2")]
    R.check("two agents: concurrent fills work and their keys never interleave",
            statuses == [0] * 6 and all(re.fullmatch("(one|two)*", v) for v in values)
            and "one" in "".join(values) and "two" in "".join(values),
            f"exits {statuses}, {values}")
    if values != ["one", "two"]:
        # As in the stress run: the other agent's focus script landed
        # between this one's and its first key.
        R.note(f"two agents: a fill went to the field the other had just focused: {values}")


def stress_agent(who, n):
    statuses = []
    for _ in range(4):
        for args in [["click", f"#s{n}"], ["type", f"#f{n}", "abc"], ["hover", f"#s{n}"],
                     ["dblclick", f"#s{n}"], ["click", f"#s{n}"]]:
            status, out = cli(who, *args)
            statuses.append((args[0], status, "" if status == 0 else out[-200:]))
    return statuses


def roaming_agent(who):
    statuses = []
    for _ in range(10):
        for page, target in [("pa", "#btn"), ("pb", "#obtn")]:
            status, out = cli(who, "click", target, page=page)
            statuses.append((page, status, "" if status == 0 else out[-200:]))
    return statuses


def case_stress(R, logs, baseline):
    who = [session(f"s{n}") for n in range(1, 6)]
    roamer = session("roam")
    time.sleep(PAUSE_S)
    lib.set_values([f"#f{n}" for n in range(1, 6)])
    clear()
    clear("pb")
    mark = logs.mark()
    started = time.time()
    with ThreadPoolExecutor(6) as pool:
        runs = [pool.submit(stress_agent, w, n) for n, w in enumerate(who, 1)]
        runs.append(pool.submit(roaming_agent, roamer))
        results = [run.result() for run in runs]
    took = time.time() - started
    time.sleep(0.5)
    window = logs.since(mark)
    R.timing(window, set(who) | {roamer})
    got, other = page_log(), page_log("pb")
    errors = [r for result in results for r in result if r[1] != 0]
    total = sum(len(result) for result in results)
    R.check(f"stress: {total} verbs from 6 agents, none failed", not errors,
            f"{took:.1f} s, failures {errors[:3]}")
    counts = [clicks_on(got, f"s{n}") for n in range(1, 6)]
    doubles = [sum(1 for e in got if e["t"] == "dblclick" and e["id"] == f"s{n}")
               for n in range(1, 6)]
    R.check("stress: every click arrived exactly once (16 clicks, 4 dblclicks each)",
            counts == [16] * 5 and doubles == [4] * 5, f"clicks {counts}, dblclicks {doubles}")
    roamed = (clicks_on(got, "btn"), clicks_on(other, "obtn"))
    R.check("stress: the agent on two pages clicked each ten times", roamed == (10, 10),
            f"{roamed}")
    typed = sum(1 for e in got if e["t"] == "input" and e["id"] in {f"f{n}" for n in range(1, 6)})
    R.check("stress: every typed character arrived exactly once (60)", typed == 60, f"{typed}")
    values = [lib.value(f"#f{n}") for n in range(1, 6)]
    R.check("stress: no two agents' keys interleaved (every field is whole bursts of abc)",
            all(re.fullmatch("(abc)*", value) for value in values)
            and sum(len(value) for value in values) == 60, f"{values}")
    if values != ["abcabcabcabc"] * 5:
        # agent-browser focuses by script a few milliseconds before its
        # first key, and another agent's focus can land between the two.
        # Five agent-browsers on one page of a plain Chrome do the same.
        R.note(f"stress: a burst went to a field another agent had just focused: {values}")
    R.check("stress: no two clicks interleaved on the page", pairs_whole(got))
    held = [act for act in window.acts if act.ticket is not None]
    unreleased = [act.ticket for act in held if act.ticket not in window.gone]
    holds = [window.hold_ms(act) for act in held]
    R.check("stress: every ticket released, none past the ceiling",
            not unreleased and not window.ceilings
            and all(h is not None and h <= lib.CEILING_MS + lib.SLACK_MS for h in holds),
            f"{len(held)} held, unreleased {unreleased[:5]}, ceilings {len(window.ceilings)}, "
            f"max hold {max((h for h in holds if h is not None), default=0):.0f} ms")
    status, _ = cli(lib.READER, "state", "agents")
    started = time.time()
    after, _ = cli(session("after"), "click", "#btn")
    R.check("stress: the app still answers and takes a click",
            status == 0 and after == 0 and time.time() - started < 5,
            f"click took {time.time() - started:.1f} s")
    new = sorted(set(window.errors) - baseline)
    R.check("stress: nothing new at ERROR in the app log", not new, f"{new[:3]}")


def discovery():
    with open(os.environ["SPECULAR_DISCOVERY_FILE"]) as file:
        found = json.load(file)
    return f"http://127.0.0.1:{found['port']}", found["secret"]


def case_no_session(R, logs):
    api, secret = discovery()
    asked = urllib.request.Request(f"{api}/pages/pa/cdp-target",
                                   headers={"x-specular-secret": secret})
    with urllib.request.urlopen(asked, timeout=10) as answer:
        socket = json.load(answer)["webSocketDebuggerUrl"]
    time.sleep(PAUSE_S)
    clear()
    mark = logs.mark()
    ran = subprocess.run([os.environ["AGENT_BROWSER_PATH"], "--session", f"presence-raw-{lib.RUN}",
                          "--cdp", socket, "click", "#btn"], capture_output=True, text=True,
                         timeout=60)
    time.sleep(0.3)
    window = logs.since(mark)
    got = page_log()
    late = [s for s in window.said if s.method == "Input.dispatchMouseEvent" and not s.agent]
    R.check("no session: the click goes at once, with no act and no cursor",
            ran.returncode == 0 and clicks_on(got, "btn") == 1 and not window.acts and bool(late),
            f"exit {ran.returncode}, acts {len(window.acts)}, {len(late)} inputs with no agent")


def case_ceiling(R, logs):
    """A held input whose cursor is never drawn goes on at the ceiling. A
    minimized window may draw no frames, so the cursor never arrives. The
    window's own minimize is not run over HTTP, so System Events does it,
    by the app's process id; that needs the Accessibility permission."""
    who = session("ceiling")
    script = ('tell application "System Events" to set miniaturized of every window of '
              f'(first process whose unix id is {os.environ["PRESENCE_APP_PID"]}) to true')
    ran = subprocess.run(["osascript", "-e", script], capture_output=True, text=True, timeout=20)
    if ran.returncode != 0:
        R.note(f"ceiling: could not minimize the window: {ran.stderr.strip()[-200:]}")
        return
    time.sleep(1.0)
    clear()
    mark = logs.mark()
    started = time.time()
    status, _ = cli(who, "click", "#btn")
    took = time.time() - started
    time.sleep(0.3)
    window = logs.since(mark)
    held = window.held(who)
    released = [window.gone.get(act.ticket) for act in held]
    if held and all(gone is not None for gone in released) and not window.ceilings:
        R.note(f"the minimized window still drew the cursor: held "
               f"{[round(window.hold_ms(a)) for a in held]} ms; the ceiling was not reached")
        return
    R.check("ceiling: an input whose cursor never arrives goes on at about a second",
            status == 0 and bool(window.ceilings) and clicks_on(page_log(), "btn") == 1
            and 0.9 < took < 2.5, f"click took {took:.2f} s, {len(window.ceilings)} at the ceiling")
