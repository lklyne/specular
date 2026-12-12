"""What presence.py checks with: the CLI run as an agent, the page's own
record of its input (site/record.js), and the app's log of each act, its
release and every CDP message a client sent (presence.sh sets the levels).

Every time is milliseconds since the epoch on this machine's clock, which
the page's Date.now() and the log's UTC stamps share.
"""

import json
import os
import re
import statistics
import subprocess
import time
from dataclasses import dataclass, field
from datetime import datetime

LOG = os.environ["PRESENCE_LOG"]
RUN = f"{os.getpid()}-{int(time.time()) % 100000}"
# The proxy's hold ceiling (HOLD_CEILING_MS) and how late its thread may be.
CEILING_MS = 1000
SLACK_MS = 150
# The proxy's pause (PAUSE_MS): a case waits this long first, so its first
# input begins a gesture even at the point the last case left the cursor.
PAUSE_S = 0.3
READER = f"presence-reader-{RUN}"

LINE = re.compile(r"^(\S+Z)\s+(\w+)\s+(\S+?): (.*)$")
FIELD = re.compile(r'(\w+)=("[^"]*"|\S+)')


def fields(text):
    """A log line's `name=value` fields, quotes taken off."""
    return {name: value.strip('"') for name, value in FIELD.findall(text)}


def stamp(text):
    """A log stamp as epoch milliseconds."""
    return datetime.fromisoformat(text.replace("Z", "+00:00")).timestamp() * 1000


def session(name):
    """A session id of this run's own: an agent-browser daemon is named by
    session and page and lives a minute, so one from an earlier run would
    answer with its refs."""
    return f"pr{RUN}-{name}"


def cli(who, *args, page="pa", timeout=60, stdout_only=False):
    """Runs `specular -f page args...` as the agent `who`. Returns (exit
    code, output), the output with what went to stderr unless
    `stdout_only`."""
    env = dict(os.environ)
    env["SPECULAR_SESSION_ID"] = who
    ran = subprocess.run(["specular", "-f", page, *args], env=env, capture_output=True,
                         text=True, timeout=timeout)
    out = ran.stdout if stdout_only else ran.stdout + ran.stderr
    return ran.returncode, out.strip()


def content(output):
    """What an agent-browser answer holds between its content markers, or
    the whole of it when it has none."""
    lines = output.splitlines()
    marks = [n for n, line in enumerate(lines) if line.startswith("--- ")]
    if len(marks) >= 2:
        lines = lines[marks[0] + 1:marks[1]]
    return "\n".join(lines).strip()


def evaluate(js, page="pa", who=READER):
    """The value of `js` on the page, which must return a JSON string."""
    status, out = cli(who, "eval", js, page=page, stdout_only=True)
    try:
        value = json.loads(content(out))
        return json.loads(value) if isinstance(value, str) else value
    except ValueError as error:
        raise RuntimeError(f"eval {js[:60]!r} gave {out[-200:]!r} (exit {status})") from error


def value(selector, page="pa", who=READER, what="value"):
    """A property of the element `selector` names."""
    return evaluate(f"JSON.stringify(document.querySelector({json.dumps(selector)}).{what})",
                    page, who)


def set_values(selectors, text="", page="pa", who=READER):
    """Sets the value of each element `selectors` names."""
    js = ", ".join(f"document.querySelector({json.dumps(s)}).value = {json.dumps(text)}"
                  for s in selectors)
    evaluate(f"JSON.stringify(({js}, 0))", page, who)


def clear(page="pa"):
    evaluate("JSON.stringify(window.__log.length = 0)", page)


def page_log(page="pa"):
    return evaluate("JSON.stringify(window.__log)", page)


def rect(selector, page="pa"):
    return evaluate(f"JSON.stringify(__rect({json.dumps(selector)}))", page)


def centre(box):
    return (box[0] + box[2] / 2, box[1] + box[3] / 2)


@dataclass
class Act:
    at: float
    agent: str
    kind: str
    x: float
    y: float
    ticket: int = None
    scroll_y: float = None


@dataclass
class Said:
    at: float
    agent: str
    method: str
    params: dict
    session: str = None


@dataclass
class Window:
    """What the log says between two marks."""
    acts: list = field(default_factory=list)
    gone: dict = field(default_factory=dict)
    said: list = field(default_factory=list)
    ceilings: list = field(default_factory=list)
    errors: list = field(default_factory=list)

    def of(self, agent):
        return [act for act in self.acts if act.agent == agent]

    def held(self, agent):
        return [act for act in self.of(agent) if act.ticket is not None]

    def inputs(self, agent):
        return [s for s in self.said if s.agent == agent and s.method.startswith("Input.")]

    def arrival(self, act):
        """When the input an act names reached the hub: the agent's last
        input message at or before the act."""
        before = [s.at for s in self.inputs(act.agent) if s.at <= act.at + 0.01]
        return before[-1] if before else None

    def hold_ms(self, act):
        arrived, gone = self.arrival(act), self.gone.get(act.ticket)
        return None if arrived is None or gone is None else gone - arrived


class Log:
    def __init__(self, path=LOG):
        self.path = path

    def mark(self):
        return os.path.getsize(self.path)

    def since(self, mark):
        window = Window()
        with open(self.path, "rb") as log:
            log.seek(mark)
            for raw in log.read().decode("utf-8", "replace").splitlines():
                read_line(raw, window)
        return window


def read_line(raw, window):
    line = LINE.match(raw)
    if not line:
        return
    at, level, _target, rest = stamp(line[1]), line[2], line[3], line[4]
    if level == "ERROR":
        window.errors.append(rest)
    if rest.startswith("an agent's input"):
        named = fields(rest)
        window.acts.append(Act(
            at=at, agent=named["agent"], kind=named["input"], x=float(named["x"]),
            y=float(named["y"]),
            ticket=int(named["ticket"]) if "ticket" in named else None,
            scroll_y=float(named["scroll_y"]) if "scroll_y" in named else None))
    elif rest.startswith("the agent's cursor is there"):
        window.gone[int(fields(rest)["ticket"])] = at
    elif rest.startswith("an input held to the ceiling"):
        window.ceilings.append(at)
    elif rest.startswith("a client said"):
        head, _, body = rest.partition(" {")
        try:
            message = json.loads("{" + body)
        except ValueError:
            return
        agent = fields(head).get("agent", "")
        window.said.append(Said(at, agent, message.get("method", ""),
                                message.get("params") or {}, message.get("sessionId")))


class Report:
    """PASS and FAIL lines, and the numbers the run ends with."""

    def __init__(self):
        self.passed = 0
        self.failed = []
        self.holds = {}
        self.views = []
        self.notes = []

    def check(self, name, ok, evidence=""):
        print(f"{'PASS' if ok else 'FAIL'} {name}{f' ({evidence})' if evidence else ''}",
              flush=True)
        if ok:
            self.passed += 1
        else:
            self.failed.append(name)
        return ok

    def note(self, text):
        print(f"NOTE {text}", flush=True)
        self.notes.append(text)

    def timing(self, window, agents):
        """Keeps every hold and every look's round trip the window shows."""
        for act in window.acts:
            if act.ticket is None or act.agent not in agents:
                continue
            held = window.hold_ms(act)
            if held is not None:
                self.holds.setdefault(act.kind, []).append(held)
            arrived = window.arrival(act)
            if arrived is not None:
                self.views.append(act.at - arrived)

    def summary(self):
        numbers = {}
        for kind, holds in sorted(self.holds.items()):
            numbers[f"hold {kind}"] = spread(holds)
        numbers["look round trip"] = spread(self.views)
        return numbers


def spread(values):
    if not values:
        return {"n": 0}
    return {"n": len(values), "median": round(statistics.median(values), 1),
            "max": round(max(values), 1)}


def near(point, want, tolerance=2.0):
    return abs(point[0] - want[0]) <= tolerance and abs(point[1] - want[1]) <= tolerance


def first(events, kinds, target=None, trusted=None):
    """The first page event of one of `kinds`, on `target` when named."""
    for event in events:
        if event["t"] in kinds and (target is None or event["id"] == target) \
                and (trusted is None or event.get("trusted") == trusted):
            return event
    return None
