#!/usr/bin/env python3
"""Report token usage of a Claude Code session, split by the subagents it ran.

Built to measure speckit-autopilot runs: the orchestrator is the main session, and every unit,
reviewer and forked skill is a subagent whose transcript sits under <session>/subagents/.

Usage:
  scripts/autopilot-tokens.py <session.jsonl | session-id> [...]   # one or more sessions
  scripts/autopilot-tokens.py --worktree [<dir>]                   # every session of a worktree
  add --json for machine-readable output
  add --rebuilds to list each cache rebuild instead: its unit, the context it re-wrote, the idle
  minutes before it, and the tool calls it waited on

Ledger mode (append-only; the numbers survive a killed run and a ledger that is never committed):
  scripts/autopilot-tokens.py --ledger <ledger> --phase <name> [--effort <e>] [--worktree [<dir>]]
      append to the ledger's `## Tokens` section one `unit` row per agent and model (the change
      since the rows already there), then the cumulative `total` and per-model `model` rows
  scripts/autopilot-tokens.py --done-line <ledger>
      print the `Tokens:` line for DONE and the issue comment, summed from the ledger's rows
  scripts/autopilot-tokens.py --report [--done <file|->]... [<ledger|dir>...]
      the cross-run table (scripts/autopilot/token-report.sh)

A session id is looked up under ~/.claude/projects/*/. --worktree defaults to the current
directory and maps it to its ~/.claude/projects/ folder the same way Claude Code does.

Columns:
  calls       API requests (one per assistant message id)
  input       uncached input tokens
  cache_w     tokens written to the prompt cache
  cache_r     tokens read from the prompt cache
  rebuilds    requests after a transcript's first that wrote over half of a 30k+ context to the
              cache: the cache had expired (5 min for subagents, 1 h for the main session) or the
              prefix changed (compaction, model switch)
  unbatched   requests that made one read-only tool call (Read, Grep, Glob, or a Bash command whose
              every step reads: cat, grep, ls, git status/log/diff, gh … view, after an optional
              cd) right after a request that did the same: a call that could have gone into the
              previous message
  output      LOWER BOUND: transcripts store usage from the start of the stream, so output is
              mostly undercounted. Input and cache columns are exact.
  peak_ctx    largest context sent in one request (input + cache_w + cache_r)
  cost_eq     input-token equivalent at API price ratios: input 1, cache write 1.25 (5m) or 2 (1h),
              cache read 0.1, output 5. Comparable across runs on the same model only.
  rebuild_eq  the part of cost_eq that the rebuilds' cache writes cost: what idle waits and
              compactions lost
"""

import json
import re
import statistics
import sys
from collections import defaultdict
from datetime import date, datetime
from pathlib import Path

PROJECTS = Path.home() / ".claude" / "projects"
FIELDS = ("calls", "input", "cache_w", "cache_r", "rebuilds", "unbatched", "output", "peak_ctx",
          "cost_eq", "rebuild_eq")
# A request that writes more than half of a context this large re-caches the conversation.
REBUILD_MIN_CTX = 30_000


def read_jsonl(path):
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if line:
                try:
                    yield json.loads(line)
                except json.JSONDecodeError:
                    continue


READ_ONLY_CMD = re.compile(
    r"^(cat|sed -n|head|tail|grep|rg|ls|find|wc|sort|uniq|cut|jq|echo|cd|pwd"
    r"|git (status|log|diff|show|branch|rev-parse|cherry|grep|ls-files)"
    r"|gh (pr|run) (view|list|checks))\b")
WRITES = re.compile(r">|-delete\b|-exec\b|\bsed -i|\bbranch -[dDmM]\b")


def read_only_bash(command):
    """True when every step of a shell command only reads: `cd d && git status | head` is a read,
    `ls; cargo build` and `cat > f` are not."""
    cmd = re.sub(r"'[^']*'|\"(?:[^\"\\]|\\.)*\"", "''", command)  # patterns may hold | ; >
    cmd = re.sub(r"\d?>\s*/dev/null|\d?>&\d", "", cmd)
    if WRITES.search(cmd):
        return False
    steps = [st.strip() for st in re.split(r"&&|\|\||;|\||\n", cmd) if st.strip()]
    for st in steps:
        st = re.sub(r"^(env\s+)?(\w+=\S*\s+)*", "", st)
        st = re.sub(r"^git\s+-C\s+\S+", "git", st)
        if not READ_ONLY_CMD.match(st):
            return False
    return bool(steps)


def read_only(block):
    name, args = block.get("name"), block.get("input") or {}
    if name in ("Read", "Grep", "Glob"):
        return True
    return name == "Bash" and read_only_bash(args.get("command", ""))


def usage_of(path):
    """Sum usage per model for one transcript. Content blocks of one message repeat its usage, so
    each message id counts once."""
    seen = set()
    first = True
    per_model = defaultdict(lambda: dict.fromkeys(FIELDS, 0))
    tools = defaultdict(list)  # message id -> read_only() of each tool call, in order
    order = []  # (message id, model) of counted messages
    for rec in read_jsonl(path):
        if rec.get("type") != "assistant":
            continue
        msg = rec.get("message") or {}
        u = msg.get("usage")
        mid = msg.get("id") or rec.get("requestId")
        for block in msg.get("content") or []:
            if isinstance(block, dict) and block.get("type") == "tool_use":
                tools[mid].append(read_only(block))
        if not u or mid in seen or msg.get("model") == "<synthetic>":
            continue
        seen.add(mid)
        order.append((mid, msg.get("model", "?")))
        cc = u.get("cache_creation") or {}
        w1h = cc.get("ephemeral_1h_input_tokens", 0)
        cw = u.get("cache_creation_input_tokens", 0)
        w5m = cw - w1h
        inp, cr, out = u.get("input_tokens", 0), u.get("cache_read_input_tokens", 0), u.get("output_tokens", 0)
        m = per_model[msg.get("model", "?")]
        m["calls"] += 1
        m["input"] += inp
        m["cache_w"] += cw
        m["cache_r"] += cr
        ctx = inp + cw + cr
        if not first and ctx >= REBUILD_MIN_CTX and cw > ctx / 2:
            m["rebuilds"] += 1
            m["rebuild_eq"] += 1.25 * w5m + 2 * w1h
        first = False
        m["output"] += out
        m["peak_ctx"] = max(m["peak_ctx"], inp + cw + cr)
        m["cost_eq"] += inp + 1.25 * w5m + 2 * w1h + 0.1 * cr + 5 * out
    prev_solo_read = False
    for mid, model in order:
        solo_read = tools[mid] == [True]
        if solo_read and prev_solo_read:
            per_model[model]["unbatched"] += 1
        prev_solo_read = solo_read
    return per_model


def extra_of(path):
    """(tool calls, wall seconds first to last record) of one transcript."""
    calls, stamps = 0, []
    for rec in read_jsonl(path):
        try:
            stamps.append(datetime.fromisoformat(rec.get("timestamp", "").replace("Z", "+00:00")).timestamp())
        except ValueError:
            pass
        if rec.get("type") == "assistant":
            calls += sum(1 for b in (rec.get("message") or {}).get("content") or []
                         if isinstance(b, dict) and b.get("type") == "tool_use")
    return calls, round(max(stamps) - min(stamps)) if stamps else 0


def tool_label(block):
    """`Bash:mise` for a shell call (its first word after an optional cd), else the tool's name."""
    name, args = block.get("name", "?"), block.get("input") or {}
    if name != "Bash":
        return name
    cmd = re.sub(r"^\s*cd\s+\S+\s*(&&|;)\s*", "", args.get("command", ""))
    cmd = re.sub(r"^(\w+=\S*\s+)+", "", cmd)
    return "Bash:" + (cmd.split() or ["?"])[0].rsplit("/", 1)[-1]


def rebuilds_of(path):
    """Each cache rebuild of one transcript: (context, cost_eq of its write, idle seconds since the
    previous request, labels of the tool calls that request made)."""
    requests, by_id = [], {}
    for rec in read_jsonl(path):
        if rec.get("type") != "assistant":
            continue
        msg = rec.get("message") or {}
        u = msg.get("usage")
        mid = msg.get("id") or rec.get("requestId")
        if not u or msg.get("model") == "<synthetic>":
            continue
        if mid not in by_id:
            try:
                when = datetime.fromisoformat(rec.get("timestamp", "").replace("Z", "+00:00")).timestamp()
            except ValueError:
                when = None
            cw = u.get("cache_creation_input_tokens", 0)
            w1h = (u.get("cache_creation") or {}).get("ephemeral_1h_input_tokens", 0)
            by_id[mid] = {"ctx": u.get("input_tokens", 0) + cw + u.get("cache_read_input_tokens", 0),
                          "cw": cw, "w1h": w1h, "when": when, "tools": []}
            requests.append(by_id[mid])
        by_id[mid]["tools"] += [tool_label(b) for b in msg.get("content") or []
                                if isinstance(b, dict) and b.get("type") == "tool_use"]
    out = []
    for prev, r in zip(requests, requests[1:]):
        if r["ctx"] >= REBUILD_MIN_CTX and r["cw"] > r["ctx"] / 2:
            idle = r["when"] - prev["when"] if r["when"] and prev["when"] else 0
            cost = 1.25 * (r["cw"] - r["w1h"]) + 2 * r["w1h"]
            out.append((r["ctx"], cost, idle, prev["tools"] or ["(turn ended)"]))
    return out


def print_rebuilds(path):
    path = Path(path)
    rows = [("orchestrator (main session)", r) for r in rebuilds_of(path)]
    sub = path.with_suffix("") / "subagents"
    for t in sorted(sub.glob("agent-*.jsonl")) if sub.is_dir() else []:
        meta_p = t.with_suffix(".meta.json")
        meta = json.loads(meta_p.read_text()) if meta_p.exists() else {}
        label = meta.get("description") or meta.get("agentType") or t.stem
        rows += [(label, r) for r in rebuilds_of(t)]
    print(f"### {path.stem}: {len(rows)} rebuild(s), {fmt(sum(r[1] for _, r in rows))} cost_eq\n")
    print("| Unit | context | cost_eq | idle min | waited on |")
    print("|---|---:|---:|---:|---|")
    for label, (ctx, cost, idle, tools) in sorted(rows, key=lambda x: -x[1][1]):
        print(f"| {label.replace('|', '/')} | {fmt(ctx)} | {fmt(cost)} | {idle / 60:.0f} | {', '.join(sorted(set(tools)))} |")
    print()


def add(a, b):
    for k in FIELDS:
        a[k] = max(a[k], b[k]) if k == "peak_ctx" else a[k] + b[k]


def total(per_model):
    t = dict.fromkeys(FIELDS, 0)
    for m in per_model.values():
        add(t, m)
    return t


def short_model(name):
    return re.sub(r"^claude-|-\d{8}$", "", name)


def session_report(path):
    path = Path(path)
    units = []  # (id, parent, label, per_model)
    units.append(("main", None, "orchestrator (main session)", usage_of(path)))
    sub = path.with_suffix("") / "subagents"
    if sub.is_dir():
        for t in sorted(sub.glob("agent-*.jsonl")):
            aid = t.stem.removeprefix("agent-")
            meta_p = t.with_suffix(".meta.json")
            skill_p = sub / f"agent-{aid}.forked-skill.json"
            meta = json.loads(meta_p.read_text()) if meta_p.exists() else {}
            if skill_p.exists():
                label = "skill:" + json.loads(skill_p.read_text()).get("skillName", "?")
            else:
                label = meta.get("description") or meta.get("agentType") or aid
            units.append((aid, meta.get("parentAgentId", "main"), label, usage_of(t)))
    return units


def tree_rows(units):
    """Rows in tree order, each with its own usage and its subtree roll-up."""
    children = defaultdict(list)
    by_id = {u[0]: u for u in units}
    for u in units[1:]:
        parent = u[1] if u[1] in by_id else "main"
        children[parent].append(u[0])
    rows = []

    def walk(uid, depth):
        _, _, label, pm = by_id[uid]
        own = total(pm)
        roll = dict(own)
        start = len(rows)
        rows.append(None)
        for c in children[uid]:
            add(roll, walk(c, depth + 1))
        models = ",".join(sorted(short_model(m) for m in pm)) or "-"
        rows[start] = dict(depth=depth, label=label, models=models, own=own, rollup=roll,
                           leaf=not children[uid])
        return roll

    walk("main", 0)
    return rows


def fmt(n):
    n = int(n)
    if n >= 1_000_000:
        return f"{n / 1e6:.1f}M"
    if n >= 1_000:
        return f"{n / 1e3:.0f}k"
    return str(n)


def print_markdown(path, units):
    rows = tree_rows(units)
    grand = rows[0]["rollup"]
    by_model = defaultdict(lambda: dict.fromkeys(FIELDS, 0))
    for _, _, _, pm in units:
        for m, v in pm.items():
            add(by_model[short_model(m)], v)
    print(f"### {Path(path).stem}\n")
    print("| Unit | Model | " + " | ".join(FIELDS) + " | share |")
    print("|---|---|" + "---:|" * (len(FIELDS) + 1))
    for r in rows:
        # Own numbers for every row; a parent's subtree is summed in its "+ children" line.
        name = "&nbsp;&nbsp;" * r["depth"] + r["label"].replace("|", "/")
        vals = r["own"]
        share = vals["cost_eq"] / grand["cost_eq"] * 100 if grand["cost_eq"] else 0
        print(f"| {name} | {r['models']} | " + " | ".join(fmt(vals[k]) for k in FIELDS)
              + f" | {share:.0f}% |")
        if not r["leaf"] and r["depth"] > 0:
            vals = r["rollup"]
            share = vals["cost_eq"] / grand["cost_eq"] * 100 if grand["cost_eq"] else 0
            print(f"| {'&nbsp;&nbsp;' * r['depth']}↳ with subagents | | "
                  + " | ".join(fmt(vals[k]) for k in FIELDS) + f" | {share:.0f}% |")
    print(f"| **Total** | | " + " | ".join(f"**{fmt(grand[k])}**" for k in FIELDS) + " | 100% |")
    print("\n| Model | " + " | ".join(FIELDS) + " |")
    print("|---|" + "---:|" * len(FIELDS))
    for m, v in sorted(by_model.items(), key=lambda kv: -kv[1]["cost_eq"]):
        print(f"| {m} | " + " | ".join(fmt(v[k]) for k in FIELDS) + " |")
    print()


# ---- the ledger's `## Tokens` section and the cross-run report ----------------------------------

TOKEN_COLS = ("Phase", "Kind", "Unit", "Model", "Effort", "Executes", "Input", "Cache read",
              "Cache write", "Output", "Cost eq", "Wall s", "Tool calls", "Rebuilds",
              "Review rounds")
NUM = ("Input", "Cache read", "Cache write", "Output", "Cost eq", "Wall s", "Tool calls", "Rebuilds")
TOKEN_INTRO = ("Append-only, written at each phase end and at the handoff by "
               "`scripts/autopilot-tokens.py --ledger`. `unit` rows hold the change since the "
               "last rows of that unit; `total` and `model` rows are cumulative. Sum only `unit` "
               "rows.")


def cells(line):
    return [c.strip() for c in line.strip().strip("|").split("|")]


def section_rows(text, heading):
    """Table rows (lists of cells, header and rule dropped) of the `## <heading>` section."""
    rows, inside = [], False
    for line in text.splitlines():
        if line.startswith("## "):
            inside = line[3:].strip() == heading
        elif inside and line.startswith("|"):
            c = cells(line)
            if c[0] and not set(c[0]) <= set("-: ") and c[0] != TOKEN_COLS[0] and c[0] != "Review":
                rows.append(c)
    return rows


def token_rows(text):
    out = []
    for c in section_rows(text, "Tokens"):
        if len(c) == len(TOKEN_COLS):
            r = dict(zip(TOKEN_COLS, c))
            for k in NUM:
                r[k] = int(r[k]) if r[k].lstrip("-").isdigit() else 0
            out.append(r)
    return out


# the YAML ledger's `tokens` fields (schemas/ledger.yml) for the columns above
YAML_TOKEN_FIELDS = {"Model": "model_name", "Effort": "effort_level", "Cache read": "cache_read",
                     "Cache write": "cache_write", "Wall s": "wall_s", "Tool calls": "tool_calls"}


def yaml_row(r):
    """A report row as the YAML ledger's `tokens` mapping."""
    return {YAML_TOKEN_FIELDS.get(c, c.lower().replace(" ", "_")): r[c] if c in NUM else str(r[c])
            for c in TOKEN_COLS}


def yaml_ledger(text):
    """A YAML ledger (schemas/ledger.yml) as the view the report reads, or None for Markdown."""
    if re.search(r"^## ", text, re.M):
        return None
    sys.path.insert(0, str(Path(__file__).resolve().parent / "autopilot"))
    import schema
    doc = schema.parse(text)
    rows = []
    for t in doc.get("tokens", []):
        r = {c: t.get(YAML_TOKEN_FIELDS.get(c, c.lower().replace(" ", "_")), "-") for c in TOKEN_COLS}
        for k in NUM:
            r[k] = int(r[k]) if isinstance(r[k], int) else 0
        rows.append(r)
    return dict(rows=rows, flow=doc.get("flow", ""), issue="#%s" % doc["issue"] if "issue" in doc else "",
                started=str(doc.get("started", "")), reviews=doc.get("reviews", []))


def meta(text, key):
    m = re.search(rf"^- \*\*{key}\*\*:\s*(.+)$", text, re.M)
    return m.group(1).strip() if m else ""


def option(argv, name, default=None):
    if name in argv:
        i = argv.index(name)
        if i + 1 < len(argv) and not argv[i + 1].startswith("--"):
            return argv[i + 1]
    return default


def current_rows(paths):
    """One row per (unit, model) over all transcripts: usage plus tool calls and wall time."""
    rows = []
    for path in paths:
        path = Path(path)
        units = [("main", "orchestrator", "self", path)]
        sub = path.with_suffix("") / "subagents"
        for t in sorted(sub.glob("agent-*.jsonl")) if sub.is_dir() else []:
            aid = t.stem.removeprefix("agent-")
            u = [x for x in session_report(path) if x[0] == aid]
            label = (u[0][2] if u else aid).replace("|", "/")
            units.append((aid, f"{label} [{aid[:6]}]", "unit", t))
        for aid, label, executes, t in units:
            calls, wall = extra_of(t)
            for i, (model, v) in enumerate(sorted(usage_of(t).items())):
                rows.append({"Unit": label if aid == "main" else label, "Model": short_model(model),
                             "Executes": executes, "Input": v["input"], "Cache read": v["cache_r"],
                             "Cache write": v["cache_w"], "Output": v["output"],
                             "Cost eq": round(v["cost_eq"]), "Rebuilds": v["rebuilds"],
                             "Tool calls": calls if i == 0 else 0, "Wall s": wall if i == 0 else 0,
                             "key": f"{path.stem}:{aid}"})
    # several sessions of one worktree share the `orchestrator` label: one row per (unit, model)
    merged = {}
    for r in rows:
        m = merged.setdefault((r["Unit"], r["Model"]), dict(r, **dict.fromkeys(NUM, 0)))
        for k in NUM:
            m[k] += r[k]
    return list(merged.values())


def fmt_row(vals):
    return "| " + " | ".join(str(vals[c]) for c in TOKEN_COLS) + " |"


def append_ledger(ledger, phase, effort, paths):
    text = Path(ledger).read_text()
    y = yaml_ledger(text)
    before = y["rows"] if y else token_rows(text)
    seen = defaultdict(lambda: dict.fromkeys(NUM, 0))
    for r in before:
        if r["Kind"] == "unit":
            for k in NUM:
                seen[(r["Unit"], r["Model"])][k] += r[k]
    new = []
    for r in current_rows(paths):
        s = seen[(r["Unit"], r["Model"])]
        d = {k: max(r[k] - s[k], 0) for k in NUM}
        if not any(d[k] for k in ("Input", "Cache read", "Cache write", "Output")):
            continue
        new.append(dict(r, **d, Phase=phase, Kind="unit", Effort=effort, **{"Review rounds": "-"}))
    allunits = [r for r in before + new if r["Kind"] == "unit"]
    rounds = len(y["reviews"]) if y else len([c for c in section_rows(text, "Review rounds") if c[0]])
    tot = dict.fromkeys(NUM, 0)
    per_model = defaultdict(lambda: dict.fromkeys(NUM, 0))
    for r in allunits:
        for k in NUM:
            tot[k] += r[k]
            per_model[r["Model"]][k] += r[k]
    base = dict(Phase=phase, Effort="-", Executes="-", **{"Review rounds": "-"})
    new.append(dict(base, Kind="total", Unit="run", Model="-", **tot) | {"Review rounds": rounds})
    for m, v in sorted(per_model.items()):
        new.append(dict(base, Kind="model", Unit=f"model:{m}", Model=m, **v))
    if y:
        sys.path.insert(0, str(Path(__file__).resolve().parent / "autopilot"))
        import schema
        schema.list_add(ledger, "tokens", [yaml_row(r) for r in new])
        print(f"{ledger}: appended {len(new)} tokens row(s) for phase {phase}")
        return
    lines = [fmt_row(r) for r in new]
    if not re.search(r"^## Tokens\s*$", text, re.M):
        head = ["", "## Tokens", "", TOKEN_INTRO, "", "| " + " | ".join(TOKEN_COLS) + " |",
                "|" + "---|" * len(TOKEN_COLS)]
        text = text.rstrip("\n") + "\n" + "\n".join(head) + "\n" + "\n".join(lines) + "\n"
    else:
        # append after the section's last table row, never touching the rows above it
        out, inside, last, heading = text.split("\n"), False, None, None
        for i, line in enumerate(out):
            if line.startswith("## "):
                inside = line[3:].strip() == "Tokens"
                if inside:
                    heading = i
            if inside and line.startswith("|"):
                last = i
        if last is None:  # the template's heading and placeholder, no table yet
            end = next((i for i in range(heading + 1, len(out)) if out[i].startswith("## ")), len(out))
            while end > heading + 1 and not out[end - 1].strip():
                end -= 1
            lines = ["", "| " + " | ".join(TOKEN_COLS) + " |", "|" + "---|" * len(TOKEN_COLS)] + lines
            last = end - 1
        out[last + 1:last + 1] = lines
        text = "\n".join(out)
    Path(ledger).write_text(text)
    print(f"{ledger}: appended {len(lines)} Tokens row(s) for phase {phase}")


def sums(rows):
    t = dict.fromkeys(NUM, 0)
    for r in rows:
        for k in NUM:
            t[k] += r[k]
    return t


def done_line(ledger):
    text = Path(ledger).read_text()
    y = yaml_ledger(text)
    t = sums(r for r in (y["rows"] if y else token_rows(text)) if r["Kind"] == "unit")
    issue = (y["issue"] if y else meta(text, "Issue")) or "#?"
    flow = (y["flow"] if y else meta(text, "Kind")) or "?"
    print(f"Tokens: {issue} flow={flow} input={t['Input']} "
          f"cache_read={t['Cache read']} cache_write={t['Cache write']} output={t['Output']} "
          f"cost_eq={t['Cost eq']}")


DONE_RE = re.compile(r"^Tokens: (#\d+) flow=(\S+) input=(\d+) cache_read=(\d+) cache_write=(\d+) "
                     r"output=(\d+) cost_eq=(\d+)", re.M)
# flow -> models its table row allows (flows/cost.md, Model and effort); other flows: any
EXPECTED = {"chore": {"sonnet", "haiku"}, "bug": {"sonnet", "haiku"}, "bugfix": {"opus", "sonnet", "haiku"}}


def family(model):
    for f in ("opus", "sonnet", "haiku"):
        if f in model:
            return f
    return model


def load_runs(paths, done_texts):
    runs = []
    files = []
    for p in map(Path, paths):
        files += sorted(set(p.rglob("*autopilot.md")) | set(p.rglob("*autopilot.yml"))) if p.is_dir() else [p]
    for f in files:
        text = f.read_text()
        y = yaml_ledger(text)
        rows = y["rows"] if y else token_rows(text)
        if not rows:
            continue
        started = y["started"] if y else meta(text, "Started")
        try:
            week = date.fromisoformat(started).strftime("%G-W%V")
        except ValueError:
            week = "-"
        reviews = [{k.capitalize(): v for k, v in r.items()} for r in y["reviews"]] if y else [
            dict(zip(("Review", "Round", "Scope", "Head", "Snapshot", "Verdict"), c))
            for c in section_rows(text, "Review rounds") if len(c) >= 6]
        runs.append(dict(flow=(y["flow"] if y else meta(text, "Kind")) or "?",
                         issue=(y["issue"] if y else meta(text, "Issue")) or "#?",
                         week=week, rows=[r for r in rows if r["Kind"] == "unit"], reviews=reviews))
    have = {r["issue"] for r in runs}
    for text in done_texts:
        for m in DONE_RE.finditer(text):
            if m.group(1) in have:
                continue
            have.add(m.group(1))
            row = dict.fromkeys(TOKEN_COLS, "-") | {
                "Phase": "run", "Unit": "DONE line", "Model": "-", "Input": int(m.group(3)),
                "Cache read": int(m.group(4)), "Cache write": int(m.group(5)),
                "Output": int(m.group(6)), "Cost eq": int(m.group(7)), "Wall s": 0,
                "Tool calls": 0, "Rebuilds": 0}
            runs.append(dict(flow=m.group(2), issue=m.group(1), week="-", rows=[row], reviews=[]))
    return runs


def table(title, head, rows):
    print(f"## {title}\n")
    print("| " + " | ".join(head) + " |")
    print("|" + "---|" * len(head))
    for r in rows:
        print("| " + " | ".join(str(c) for c in r) + " |")
    print()


def ratio(t):
    d = t["Input"] + t["Cache read"] + t["Cache write"]
    return f"{t['Cache read'] / d:.2f}" if d else "-"


def report(paths, done_texts):
    runs = load_runs(paths, done_texts)
    allrows = [dict(r, flow=run["flow"], issue=run["issue"], week=run["week"])
               for run in runs for r in run["rows"]]
    print("# Token report\n")
    print(f"runs: {len(runs)}  rows: {len(allrows)}\n")
    t = sums(allrows)
    table("Totals", ["Input", "Cache read", "Cache write", "Output", "Cost eq", "Cache-read ratio"],
          [[t["Input"], t["Cache read"], t["Cache write"], t["Output"], t["Cost eq"], ratio(t)]])
    for title, key in (("By flow", "flow"), ("By phase", "Phase"), ("By model", "Model"),
                       ("By issue", "issue"), ("By week", "week")):
        groups = defaultdict(list)
        for r in allrows:
            groups[r[key]].append(r)
        table(title, [title[3:].capitalize(), "Input", "Cache read", "Cache write", "Output",
                      "Cost eq", "Cache-read ratio"],
              [[k, *(sums(v)[c] for c in ("Input", "Cache read", "Cache write", "Output", "Cost eq")),
                ratio(sums(v))] for k, v in sorted(groups.items())])
    tasks = defaultdict(list)
    for r in allrows:
        tasks[(r["issue"], r["flow"], re.sub(r" \[\w+\]$", "", r["Unit"]), r["Phase"])].append(r)
    cost = {k: sums(v)["Cost eq"] for k, v in tasks.items()}
    ranked = sorted(cost.items(), key=lambda kv: (-kv[1], kv[0]))
    table("Top costs", ["Issue", "Flow", "Phase", "Unit", "Cost eq"],
          [[k[0], k[1], k[3], k[2], v] for k, v in ranked[:5]])
    out = []
    for flow in sorted({k[1] for k in cost}):
        vals = [v for k, v in cost.items() if k[1] == flow]
        med = statistics.median(vals)
        out += [f"- task above 2x the {flow} median ({med:g}): {k[0]} {k[3]} {k[2]} = {v}"
                for k, v in ranked if k[1] == flow and v > 2 * med and len(vals) > 1]
    nothing = re.compile(r"^(APPROVED|CLEAN|OK|PASS|CHANGES: 0)\b", re.I)
    again = unchanged = 0
    for run in runs:
        for rv in run["reviews"]:
            if rv["Round"].isdigit() and int(rv["Round"]) >= 2:
                again += 1
                if nothing.match(rv["Verdict"]):
                    unchanged += 1
            elif rv["Round"].isdigit() and nothing.match(rv["Verdict"]):
                out.append(f"- review round that found nothing: {run['issue']} {rv['Review']} "
                           f"round {rv['Round']}")
        labels = defaultdict(int)
        for r in run["rows"]:
            labels[(r["Phase"], re.sub(r" \[\w+\]$", "", r["Unit"]))] += 1
        out += [f"- retry loop: {run['issue']} {p} {u} ran {n} times"
                for (p, u), n in sorted(labels.items()) if n >= 3 and u != "orchestrator"]
    print("## Outliers\n")
    print("\n".join(out) if out else "none")
    print()
    hints = []
    for flow, ok in sorted(EXPECTED.items()):
        for fam in ("opus", "sonnet"):
            if fam in ok:
                continue
            v = [r for r in allrows if r["flow"] == flow and family(r["Model"]) == fam]
            if v:
                hints.append(f"- flow {flow}: {len(v)} row(s), cost {sums(v)['Cost eq']}, ran on "
                             f"{fam}; the model table allows {'/'.join(sorted(ok - {'haiku'}))}")
    if again:
        hints.append(f"- re-review: {unchanged} of {again} later review round(s) changed nothing")
    rebuilt = sorted(((sums(run["rows"])["Rebuilds"], run["issue"]) for run in runs), reverse=True)
    hints += [f"- {i}: {n} cache rebuild(s) (context re-written after an idle wait, /clear or restart)"
              for n, i in rebuilt if n]
    print("## Hints\n")
    print("\n".join(hints) if hints else "none")


def run_report(argv):
    done, paths, i = [], [], 0
    while i < len(argv):
        if argv[i] == "--done":
            f = argv[i + 1]
            done.append(sys.stdin.read() if f == "-" else Path(f).read_text())
            i += 2
        else:
            paths.append(argv[i])
            i += 1
    report(paths or ["specs"], done)
    return 0


def resolve(arg):
    p = Path(arg)
    if p.is_file():
        return [p]
    hits = sorted(PROJECTS.glob(f"*/{arg}.jsonl"))
    if not hits:
        sys.exit(f"no transcript for {arg!r}")
    return hits


def worktree_sessions(d):
    folder = PROJECTS / re.sub(r"[^A-Za-z0-9]", "-", str(Path(d).resolve()))
    hits = sorted(folder.glob("*.jsonl"), key=lambda p: p.stat().st_mtime)
    if not hits:
        sys.exit(f"no sessions in {folder}")
    return hits


def main(argv):
    if argv and argv[0] == "--report":
        return run_report(argv[1:])
    if argv and argv[0] == "--done-line":
        done_line(argv[1])
        return 0
    if argv and argv[0] == "--ledger":
        wt = option(argv, "--worktree", ".")
        sessions = worktree_sessions(wt) if "--worktree" in argv else [
            p for a in argv[1:] if not a.startswith("--") and a not in (argv[1], option(argv, "--phase"),
                                                                       option(argv, "--effort"))
            for p in resolve(a)]
        append_ledger(argv[1], option(argv, "--phase", "run"), option(argv, "--effort", "-"), sessions)
        return 0
    as_json = "--json" in argv
    rebuilds = "--rebuilds" in argv
    argv = [a for a in argv if a not in ("--json", "--rebuilds")]
    if not argv or argv[0] in ("-h", "--help"):
        print(__doc__)
        return 0
    if argv[0] == "--worktree":
        paths = worktree_sessions(argv[1] if len(argv) > 1 else ".")
    else:
        paths = [p for a in argv for p in resolve(a)]
    out = []
    for p in paths:
        if rebuilds:
            print_rebuilds(p)
            continue
        units = session_report(p)
        if as_json:
            out.append({"session": str(p), "units": [
                dict(r, own={k: round(v) for k, v in r["own"].items()},
                     rollup={k: round(v) for k, v in r["rollup"].items()})
                for r in tree_rows(units)]})
        else:
            print_markdown(p, units)
    if as_json:
        json.dump(out, sys.stdout, indent=1)
        print()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
