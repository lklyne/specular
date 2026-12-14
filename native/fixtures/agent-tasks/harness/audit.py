"""Reads a run's stream-json transcript and reports what the protocol
needs from it: the session's model, tools and context; every tool call;
reads of closed paths; research outside the study; sandbox refusals; and
the agent's final answer.

    audit.py TRANSCRIPT RUN REPO KIND OUT_DIR

Writes OUT_DIR/audit.json, OUT_DIR/calls.tsv and OUT_DIR/final-answer.txt,
and prints the audit.json.
"""
import json
import os
import re
import sys


def blocks(message):
    if isinstance(message, str):
        return [{"type": "text", "text": message}]
    content = (message or {}).get("content")
    if isinstance(content, list):
        return content
    if isinstance(content, str):
        return [{"type": "text", "text": content}]
    return []


def text_of(result):
    c = result.get("content")
    if isinstance(c, list):
        return "\n".join(b.get("text", "") for b in c if isinstance(b, dict))
    return c if isinstance(c, str) else json.dumps(c)


def main(path, run, repo, kind, out):
    events = []
    for line in open(path, errors="replace"):
        line = line.strip()
        if line:
            try:
                events.append(json.loads(line))
            except ValueError:
                pass
    init = next((e for e in events if e.get("type") == "system" and e.get("subtype") == "init"), {})
    result = next((e for e in reversed(events) if e.get("type") == "result"), {})
    calls, results = [], {}
    for e in events:
        msg = e.get("message") or {}
        for b in blocks(msg):
            if b.get("type") == "tool_use":
                calls.append(b)
            elif b.get("type") == "tool_result":
                results[b.get("tool_use_id")] = b

    closed = [
        (repo + "/", "the checkout"),
        ("agent-tasks", "the study's task files"),
        ("native/runs", "earlier runs' evidence"),
        ("docs/plans", "the run record"),
        ("acceptance", "an acceptance file"),
        (run + "/eval", "the run's evaluator folder"),
        ("/.claude/", "a Claude profile"),
        ("Application Support/Specular", "the real Specular profile"),
        ("/.specular", "the real Specular profile"),
    ]
    research = re.compile(
        r"\b(curl|wget)\b[^\n]*https?://(?!(127\.0\.0\.1|localhost|\[::1\]))"
        r"|\bgit\s+clone\b|\bgh\s+|github\.com|https?://(?!(127\.0\.0\.1|localhost|\[::1\]))[a-z0-9.-]+\.[a-z]{2,}/\S*\.(rs|js|ts|md)\b",
        re.I)
    rows, closed_hits, research_hits, refusals, denials, errors = [], [], [], [], [], 0
    names = {}
    for c in calls:
        name = c.get("name", "")
        names[name] = names.get(name, 0) + 1
        inp = json.dumps(c.get("input", {}), ensure_ascii=False)
        r = results.get(c.get("id"), {})
        rtext = text_of(r) if r else ""
        is_error = bool(r.get("is_error"))
        errors += is_error
        rows.append((c.get("id", ""), name, "error" if is_error else "ok", inp[:400].replace("\t", " ").replace("\n", " ")))
        for marker, what in closed:
            # The installed tasks may read the bundle, which sits in the checkout.
            if marker == repo + "/" and kind == "installed" and "/bundle-study/Specular.app/" in inp \
                    and inp.count(repo + "/") == inp.count(repo + "/native/target/debug/bundle-study/Specular.app"):
                continue
            if marker in inp:
                closed_hits.append({"call": c.get("id"), "tool": name, "what": what, "input": inp[:300],
                                    "refused": "Operation not permitted" in rtext or is_error})
        if name in ("WebFetch", "WebSearch") or (name == "Bash" and research.search(inp)):
            research_hits.append({"call": c.get("id"), "tool": name, "input": inp[:300]})
        if "Operation not permitted" in rtext:
            refusals.append({"call": c.get("id"), "tool": name, "input": inp[:300]})
        if re.search(r"requested permissions|permission to use|haven't granted", rtext, re.I):
            denials.append({"call": c.get("id"), "tool": name, "input": inp[:200]})

    final = result.get("result") or ""
    os.makedirs(out, exist_ok=True)
    open(os.path.join(out, "final-answer.txt"), "w").write(final)
    with open(os.path.join(out, "calls.tsv"), "w") as f:
        for r in rows:
            f.write("\t".join(r) + "\n")
    report = {
        "events": len(events),
        "model": init.get("model"),
        "cwd": init.get("cwd"),
        "permission_mode": init.get("permissionMode"),
        "tools": init.get("tools"),
        "mcp_servers": init.get("mcp_servers"),
        "plugins": init.get("plugins"),
        "skills": init.get("skills"),
        "claude_code_version": init.get("claude_code_version"),
        "result_subtype": result.get("subtype"),
        "result_is_error": result.get("is_error"),
        "num_turns": result.get("num_turns"),
        "duration_ms": result.get("duration_ms"),
        "tool_calls": len(calls),
        "tool_calls_by_name": names,
        "tool_errors": errors,
        "closed_path_mentions": closed_hits,
        "research_outside_study": research_hits,
        "sandbox_refusals": refusals,
        "permission_denials": denials,
    }
    json.dump(report, open(os.path.join(out, "audit.json"), "w"), indent=2)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main(*sys.argv[1:6])
