#!/usr/bin/env python3
"""Schemas of the autopilot formats (#2484): validate, create, document and check them.

Stdlib only: mise installs no YAML library, so this holds a reader for the YAML subset the schemas
and documents use (block maps and lists, flow lists and maps, quoted and plain scalars, `|` blocks).

  schema.py validate <kind> <file|->      `valid <kind>`, or one `invalid <field>: <why>` per fault (exit 1)
  schema.py new <kind> [key=value ...]    a valid document from the schema's examples
  schema.py fields <kind>                 top-level `name type required`
  schema.py kinds                         every kind
  schema.py json <file|->                 the document as JSON
  schema.py doc <kind>                    the Markdown a skill file quotes
  schema.py render <kind> <file|->        a document as Markdown (issue and PR bodies)
  schema.py receive <file|->              validate a received message; on a fault print `A <unit>: invalid <field>`
  schema.py decision-add <ledger> <phase> <question> <answer> <by> <evidence>
                                          append the next D<n> row to a YAML ledger's decisions
  schema.py escalation <ledger> clear|set <text>   set a YAML ledger's escalation field (clear: `None.`)
  schema.py set <ledger> <key> <value>    set a top-level string field of a YAML ledger (ledger-repair.sh)
  schema.py link-pr <ledger> <pr> <milestone-id|design>
                                          give a milestone its `pr`, or append a `design` entry to `prs`
  schema.py drift [--fix]                 skill files and scripts against the schemas
"""
import json
import os
import re
import sys

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
SKILLS = os.path.join(ROOT, ".claude", "skills")
DIR = os.environ.get("AUTOPILOT_SCHEMAS") or os.path.join(SKILLS, "speckit-autopilot", "schemas")


class YamlError(Exception):
    pass


KEY = re.compile(r"^([A-Za-z_][\w.\-]*):(?:\s+(.*))?$")
SAFE = re.compile(r"[A-Za-z0-9_./@-][A-Za-z0-9_./@ -]*")


def _strip_comment(s):
    q, i = None, 0
    while i < len(s):
        c = s[i]
        if q:
            if c == "\\" and q == '"':
                i += 1
            elif c == q:
                q = None
        elif c in "\"'" and (i == 0 or s[i - 1] in " [{,:"):
            q = c
        elif c == "#" and (i == 0 or s[i - 1] in " \t"):
            return s[:i].rstrip()
        i += 1
    return s.rstrip()


def _quoted(s, i):
    """The quoted string starting at s[i], and the index after it."""
    q = s[i]
    j = i + 1
    while j < len(s):
        if s[j] == "\\" and q == '"':
            j += 2
            continue
        if s[j] == q:
            if q == "'" and s[j + 1:j + 2] == q:
                j += 2
                continue
            break
        j += 1
    else:
        raise YamlError("unterminated quote")
    tok = s[i:j + 1]
    return (json.loads(tok) if q == '"' else tok[1:-1].replace("''", "'")), j + 1


def _plain(tok):
    if tok in ("true", "false"):
        return tok == "true"
    if tok in ("null", "~"):
        return None
    if re.fullmatch(r"-?(0|[1-9]\d*)", tok):
        return int(tok)
    return tok


def _flow(s, i):
    while i < len(s) and s[i] == " ":
        i += 1
    if i >= len(s):
        raise YamlError("unexpected end of flow value")
    if s[i] in "[{":
        close, out = ("]", []) if s[i] == "[" else ("}", {})
        i += 1
        while True:
            while i < len(s) and s[i] == " ":
                i += 1
            if i >= len(s):
                raise YamlError("unterminated flow value")
            if s[i] == close:
                return out, i + 1
            if close == "}":
                j = s.find(":", i)
                if j < 0:
                    raise YamlError("flow map without a colon")
                key = s[i:j].strip()
                v, i = _flow(s, j + 1)
                out[key] = v
            else:
                v, i = _flow(s, i)
                out.append(v)
            while i < len(s) and s[i] == " ":
                i += 1
            if i < len(s) and s[i] == ",":
                i += 1
    if s[i] in "\"'":
        return _quoted(s, i)
    j = i
    while j < len(s) and s[j] not in ",]}":
        j += 1
    return _plain(s[i:j].strip()), j


def _scalar(s):
    s = s.strip()
    if s[0] in "[{":
        v, i = _flow(s, 0)
        if s[i:].strip():
            raise YamlError("text after a flow value: " + s[i:])
        return v
    if s[0] in "\"'":
        v, i = _quoted(s, 0)
        if s[i:].strip():
            raise YamlError("text after a quoted value: " + s[i:])
        return v
    return _plain(s)


class _Parser:
    def __init__(self, text):
        self.raw = text.split("\n")
        self.lines = []
        for n, r in enumerate(self.raw):
            if "\t" in r[:len(r) - len(r.lstrip())]:
                raise YamlError("line %d: tab in indentation" % (n + 1))
            c = _strip_comment(r)
            if c.strip() in ("", "---"):
                continue
            self.lines.append([len(c) - len(c.lstrip(" ")), c.strip(), n])
        self.pos = 0

    def node(self, ind):
        _, txt, _ = self.lines[self.pos]
        if txt == "-" or txt.startswith("- "):
            return self.seq(ind)
        if KEY.match(txt):
            return self.map(ind)
        self.pos += 1
        return _scalar(txt)

    def child(self, ind):
        if self.pos < len(self.lines):
            nxt = self.lines[self.pos]
            if nxt[0] > ind:
                return self.node(nxt[0])
            if nxt[0] == ind and (nxt[1] == "-" or nxt[1].startswith("- ")):
                return self.seq(ind)
        return None

    def block(self, ri, ind):
        out, end, base = [], ri + 1, None
        while end < len(self.raw):
            r = self.raw[end]
            if r.strip() == "":
                out.append("")
            else:
                cur = len(r) - len(r.lstrip(" "))
                if cur <= ind:
                    break
                base = cur if base is None else min(base, cur)
                out.append(r)
            end += 1
        while out and out[-1] == "":
            out.pop()
        while self.pos < len(self.lines) and self.lines[self.pos][2] < end:
            self.pos += 1
        return "\n".join(x[base:] if x else "" for x in out)

    def map(self, ind):
        d = {}
        while self.pos < len(self.lines) and self.lines[self.pos][0] == ind:
            _, txt, ri = self.lines[self.pos]
            if txt == "-" or txt.startswith("- "):
                break
            m = KEY.match(txt)
            if not m:
                raise YamlError("line %d: expected `key: value`: %s" % (ri + 1, txt))
            key, val = m.group(1), (m.group(2) or "")
            if key in d:
                raise YamlError("line %d: duplicate key %s" % (ri + 1, key))
            self.pos += 1
            if val == "":
                d[key] = self.child(ind)
            elif val == "|":
                d[key] = self.block(ri, ind)
            else:
                try:
                    d[key] = _scalar(val)
                except (YamlError, ValueError) as e:
                    raise YamlError("line %d: %s" % (ri + 1, e))
        if self.pos < len(self.lines) and self.lines[self.pos][0] > ind:
            raise YamlError("line %d: unexpected indentation" % (self.lines[self.pos][2] + 1))
        return d

    def seq(self, ind):
        out = []
        while self.pos < len(self.lines) and self.lines[self.pos][0] == ind:
            _, txt, ri = self.lines[self.pos]
            if not (txt == "-" or txt.startswith("- ")):
                break
            rest = txt[1:].strip()
            if rest == "":
                self.pos += 1
                out.append(self.child(ind))
                continue
            new_ind = ind + len(txt) - len(txt[1:].lstrip())
            if KEY.match(rest) and rest[0] not in "\"'[{":
                self.lines[self.pos] = [new_ind, rest, ri]
                out.append(self.map(new_ind))
            else:
                self.pos += 1
                try:
                    out.append(_scalar(rest))
                except (YamlError, ValueError) as e:
                    raise YamlError("line %d: %s" % (ri + 1, e))
        return out


def parse(text):
    p = _Parser(text)
    if not p.lines:
        raise YamlError("empty document")
    v = p.node(p.lines[0][0])
    if p.pos < len(p.lines):
        raise YamlError("line %d: unexpected content" % (p.lines[p.pos][2] + 1))
    return v


def _dump_scalar(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if v is None:
        return "null"
    if isinstance(v, int):
        return str(v)
    if SAFE.fullmatch(v) and not v.endswith(" ") and _plain(v) == v and not re.fullmatch(r"-?\d+", v):
        return v
    return json.dumps(v, ensure_ascii=False)


def dump(v, ind=0):
    pad = " " * ind
    out = []
    if isinstance(v, dict):
        for k, x in v.items():
            if isinstance(x, dict) and x:
                out.append("%s%s:" % (pad, k))
                out += dump(x, ind + 2)
            elif isinstance(x, list) and x:
                out.append("%s%s:" % (pad, k))
                out += dump(x, ind + 2)
            elif isinstance(x, str) and "\n" in x and not x.endswith("\n") and x.strip() == x and "\n\n" not in x:
                out.append("%s%s: |" % (pad, k))
                out += [pad + "  " + ln for ln in x.split("\n")]
            else:
                out.append("%s%s: %s" % (pad, k, "{}" if isinstance(x, dict) else "[]" if isinstance(x, list) else _dump_scalar(x)))
    else:
        for x in v:
            if isinstance(x, dict) and x:
                sub = dump(x, ind + 2)
                sub[0] = pad + "- " + sub[0][ind + 2:]
                out += sub
            else:
                out.append("%s- %s" % (pad, "[]" if isinstance(x, list) else _dump_scalar(x)))
    return out


# ---- schemas ----

def kinds():
    return sorted(f[:-4] for f in os.listdir(DIR) if f.endswith(".yml") and f != "enums.yml")


def load(kind):
    path = os.path.join(DIR, kind + ".yml")
    if not re.fullmatch(r"[a-z][a-z-]*", kind) or not os.path.isfile(path):
        raise KeyError(kind)
    with open(path) as f:
        return parse(f.read())


def enums():
    with open(os.path.join(DIR, "enums.yml")) as f:
        return parse(f.read())


def sub_fields(spec):
    return spec.get("fields") or (load(spec["ref"])["fields"] if spec.get("ref") else None)


def _required(spec, doc):
    r = spec.get("required", True)
    if isinstance(r, dict):
        return doc.get(r["field"]) == r["equals"]
    return r


def check_value(v, spec, path, errs, en):
    t = spec["type"]
    ok, why = True, ""
    if t == "string":
        ok, why = isinstance(v, str) and v.strip() != "", "a non-empty string"
    elif t == "text":
        ok, why = isinstance(v, str), "text"
    elif t == "int":
        ok, why = isinstance(v, int) and not isinstance(v, bool), "an integer"
    elif t == "bool":
        ok, why = isinstance(v, bool), "true or false"
    elif t == "date":
        ok, why = isinstance(v, str) and re.fullmatch(r"\d{4}-\d{2}-\d{2}", v) is not None, "a date YYYY-MM-DD"
    elif t == "sha":
        ok, why = re.fullmatch(r"[0-9a-f]{7,40}", str(v) if isinstance(v, (str, int)) and not isinstance(v, bool) else "") is not None, "a hex commit SHA (7 to 40)"
    elif t.startswith("enum:"):
        vals = en[t[5:]]
        ok, why = isinstance(v, str) and v in vals, "one of " + ", ".join(vals)
    elif t.startswith("const:"):
        ok, why = str(v) == t[6:], "exactly " + t[6:]
    elif t == "list":
        if not isinstance(v, list):
            ok, why = False, "a list"
        elif len(v) < spec.get("min", 0):
            ok, why = False, "at least %d item(s)" % spec["min"]
        else:
            fields = sub_fields(spec)
            for i, item in enumerate(v):
                if fields is not None:
                    check_map(item, fields, "%s[%d]" % (path, i), errs, en)
                else:
                    check_value(item, {"type": spec.get("of", "string")}, "%s[%d]" % (path, i), errs, en)
    elif t == "map":
        check_map(v, sub_fields(spec), path, errs, en)
    else:
        raise ValueError("schema type %s" % t)
    if not ok:
        errs.append("invalid %s: expected %s" % (path, why))


def check_map(doc, fields, path, errs, en):
    pre = path + "." if path else ""
    if not isinstance(doc, dict):
        errs.append("invalid %s: expected a map" % (path or "document"))
        return
    for name, spec in fields.items():
        if name not in doc or doc[name] is None:
            if _required(spec, doc):
                errs.append("invalid %s%s: missing" % (pre, name))
            continue
        check_value(doc[name], spec, pre + name, errs, en)
    for name in doc:
        if name not in fields:
            errs.append("invalid %s%s: unknown field" % (pre, name))


def validate(kind, doc):
    errs = []
    check_map(doc, load(kind)["fields"], "", errs, enums())
    return errs


def example(spec, en):
    t = spec["type"]
    if "example" in spec:
        return spec["example"]
    if t.startswith("enum:"):
        return en[t[5:]][0]
    if t.startswith("const:"):
        return t[6:]
    if t == "list":
        fields = sub_fields(spec)
        if fields is not None:
            return [example_map(fields, en)]
        return [example({"type": spec.get("of", "string")}, en)] if spec.get("min", 0) else []
    if t == "map":
        return example_map(sub_fields(spec), en)
    return {"string": "text", "text": "", "int": 1, "bool": True, "date": "2026-01-01", "sha": "0123456"}[t]


def example_map(fields, en):
    d = {}
    for n, s in fields.items():
        if _required(s, d):
            d[n] = example(s, en)
    return d


def read_doc(arg):
    return sys.stdin.read() if arg == "-" else open(arg).read()


# ---- documentation and Markdown ----

def doc_block(kind):
    s = load(kind)
    en = enums()
    rows = ["| Field | Type | Required | Values or note |", "|---|---|---|---|"]

    def walk(fields, pre):
        for n, sp in fields.items():
            t = sp["type"]
            req = sp.get("required", True)
            req = "yes" if req is True else "no" if req is False else "when %s is %s" % (req["field"], req["equals"])
            note = ""
            if t.startswith("enum:"):
                note = ", ".join(en[t[5:]])
            elif t.startswith("const:"):
                note = t[6:]
            elif sp.get("about"):
                note = sp["about"]
            if t == "list" and sp.get("ref"):
                t = "list of %s" % sp["ref"]
            elif t == "map" and sp.get("ref"):
                t = sp["ref"]
            rows.append("| `%s%s` | %s | %s | %s |" % (pre, n, t, req, note))
            if sp.get("fields"):
                walk(sp["fields"], pre + n + ("[]." if t == "list" else "."))
    walk(s["fields"], "")
    ex = "\n".join(["# schema: " + kind] + dump(example_map(s["fields"], en)))
    return "**%s** (`schema:%s`): %s\n\n%s\n\n```yaml\n%s\n```" % (kind, kind, s.get("about", ""), "\n".join(rows), ex)


def render_plan(doc):
    """The marked plan section of an epic body (#2485); a milestone's `task` links its tracker task."""
    def bullets(v):
        return "\n".join("- " + x for x in v) if v else "None."
    ms = doc.get("milestones") or []
    rows = ["| ID | Milestone | Flow, effort | Depends on | Task |", "|---|---|---|---|---|"]
    for m in ms:
        rows.append("| %s | %s | %s, %s | %s | %s |" % (m["id"], m["title"], m["flow"], m["effort"],
                    ", ".join(m.get("depends") or []) or "-", ("#%s" % m["task"]) if m.get("task") else "-"))
    parts = ["<!-- plan:start -->", "## Plan", "### Goal\n\n" + (doc.get("goal") or ""),
             "### Scope\n\n" + bullets(doc.get("scope")), "### Out of scope\n\n" + bullets(doc.get("out_of_scope")),
             "### Dependency order\n\n" + (doc.get("dependency_order") or ""), "### Risks\n\n" + bullets(doc.get("risks")),
             "### Decisions\n\n" + bullets(doc.get("decisions")), "### Milestones\n\n" + "\n".join(rows)]
    for m in ms:
        parts.append("#### %s %s\n\n%s\n\n**Acceptance**\n%s\n\n**Tests**\n%s" % (
            m["id"], m["title"], m.get("goal") or "", bullets(m.get("acceptance")), bullets(m.get("tests"))))
    parts.append("<!-- plan:end -->")
    return "\n\n".join(parts) + "\n"


def render(kind, doc):
    if kind == "plan":
        return render_plan(doc)
    out = []
    for name, spec in load(kind)["fields"].items():
        v = doc.get(name)
        if v in (None, "", [], {}):
            continue
        title = name.replace("_", " ").capitalize()
        if isinstance(v, list):
            out.append("## %s\n\n%s\n" % (title, "\n".join("- " + (x if isinstance(x, str) else json.dumps(x)) for x in v)))
        elif spec["type"] == "text" or (isinstance(v, str) and "\n" in v):
            out.append("## %s\n\n%s\n" % (title, v))
        else:
            out.append("**%s**: %s" % (title, v))
    scal = [x for x in out if x.startswith("**")]
    body = [x for x in out if not x.startswith("**")]
    text = "\n\n".join(body + ["\n".join(scal)] if scal else body)
    if kind == "pr" and doc.get("issue"):
        text += "\n\nRefs #%s" % doc["issue"]
    return text.strip() + "\n"


# ---- drift ----

BEGIN = re.compile(r"<!-- schema:begin ([a-z-]+) -->")
SHARED = {"unit": "string", "issue": "int", "pr": "int", "sha": "sha", "flow": "enum:flow",
          "effort": "enum:effort", "model": "enum:model", "state": "enum:state"}


def scanned():
    files = []
    for base, dirs, names in os.walk(SKILLS):
        if re.search(r"/tests(/|$)", base):
            continue
        for n in names:
            if n.endswith(".md"):
                files.append(os.path.join(base, n))
    sd = os.path.join(ROOT, "scripts", "autopilot")
    scripts = [os.path.join(sd, n) for n in sorted(os.listdir(sd)) if n.endswith((".sh", ".py")) and n != "schema.py"]
    return sorted(f for f in files if os.sep + "speckit-autopilot" + os.sep in f or os.sep + "coordinator" + os.sep in f), scripts


def all_field_names(fields, acc):
    for n, sp in fields.items():
        acc.add(n)
        if sp.get("fields"):
            all_field_names(sp["fields"], acc)


def resolve(kind, path):
    fields = load(kind)["fields"]
    for part in path.split("."):
        part = re.sub(r"\[\]$", "", part)
        if part not in fields:
            return False
        fields = sub_fields(fields[part]) or {}
    return True


def done_kind(doc):
    """The schema kind of a `msg: DONE` message: a plan unit's is `plan-done`."""
    return "plan-done" if isinstance(doc, dict) and doc.get("flow") == "plan" else "done"


def drift(fix):
    errs = []
    en = enums()
    mds, scripts = scanned()
    ks = kinds()
    text_of = {}
    for f in mds + scripts:
        with open(f, errors="replace") as fh:
            text_of[f] = fh.read()
    for f in mds:
        t = text_of[f]
        rel = os.path.relpath(f, ROOT)
        # generated blocks equal the schema's
        def sync(m):
            k = m.group(1)
            if k not in ks:
                errs.append("%s: schema block for unknown kind %s" % (rel, k))
                return m.group(0)
            return "<!-- schema:begin %s -->\n%s\n<!-- schema:end %s -->" % (k, doc_block(k), k)
        new = re.sub(r"<!-- schema:begin ([a-z-]+) -->.*?<!-- schema:end \1 -->", sync, t, flags=re.S)
        if new != t:
            if fix:
                open(f, "w").write(new)
                text_of[f] = new
            else:
                errs.append("%s: a schema block is out of date (run schema.sh drift --fix)" % rel)
        # yaml examples validate
        for m in re.finditer(r"```yaml\n# schema: ([a-z-]+)\n(.*?)```", text_of[f], flags=re.S):
            if m.group(1) not in ks:
                errs.append("%s: example of unknown kind %s" % (rel, m.group(1)))
                continue
            try:
                for e in validate(m.group(1), parse(m.group(2))):
                    errs.append("%s: example %s: %s" % (rel, m.group(1), e))
            except YamlError as e:
                errs.append("%s: example %s: %s" % (rel, m.group(1), e))
        # `schema:<kind>.<field>` references
        for m in re.finditer(r"`schema:([a-z-]+)(?:\.([\w.\[\]]+))?`", text_of[f]):
            if m.group(1) not in ks:
                errs.append("%s: %s names no schema" % (rel, m.group(0)))
            elif m.group(2) and not resolve(m.group(1), m.group(2)):
                errs.append("%s: %s: the schema has no such field" % (rel, m.group(0)))
        # enum values named for a shared field in inline code, e.g. `flow:chore` or `state: running`
        for m in re.finditer(r"`(state|flow|effort|model)[:=] ?\"?([a-z][a-z-]*)\"?`", re.sub(r"```.*?```", "", text_of[f], flags=re.S)):
            if m.group(2) not in en[m.group(1)]:
                errs.append("%s: %s: %s is not in the schema's %s values" % (rel, m.group(1), m.group(2), m.group(1)))
    for f in mds + scripts:
        for m in re.finditer(r"schema\.(?:sh|py) (?:validate|new|doc|fields|render) ([a-z][a-z-]*)", text_of[f]):
            if m.group(1) not in ks:
                errs.append("%s: `%s` names no schema kind" % (os.path.relpath(f, ROOT), m.group(0)))
    # shared names keep one type; every field is used somewhere
    names = set()
    for k in ks:
        fields = load(k)["fields"]
        all_field_names(fields, names)

        def shared(fs, k):
            for n, sp in fs.items():
                if n in SHARED and sp["type"] != SHARED[n]:
                    errs.append("schema %s: shared field %s has type %s, want %s" % (k, n, sp["type"], SHARED[n]))
                if sp.get("fields"):
                    shared(sp["fields"], k)
        shared(fields, k)
        for e in re.findall(r"enum:([\w]+)", json.dumps(fields)):
            if e not in en:
                errs.append("schema %s: unknown enum %s" % (k, e))
    # generated blocks and examples list every field: only prose and scripts count as use
    blob = re.sub(r"<!-- schema:begin.*?<!-- schema:end [a-z-]+ -->", "", "\n".join(text_of.values()), flags=re.S)
    for n in sorted(names):
        if not re.search(r"(?<![\w-])%s(?![\w-])" % re.escape(n), blob):
            errs.append("schema field %s is used in no skill file or script" % n)
    for e in en:
        if not re.search(r"enum:%s\b" % e, json.dumps([load(k) for k in ks])):
            errs.append("enum %s is used by no schema" % e)
    return errs


def review_add(path, row):
    """Append one reviews row to a YAML ledger as text (comments and layout stay); parse-checked."""
    list_add(path, "reviews", [row])


def _key_span(lines, key):
    """(index, end) of the top-level `key:` block in a YAML ledger's lines, trailing blanks and comments
    left out; index is None when the key is absent."""
    idx = next((i for i, ln in enumerate(lines) if re.match(key + ":", ln)), None)
    if idx is None:
        return None, len(lines)
    end = next((j for j in range(idx + 1, len(lines)) if re.match(r"[A-Za-z_]", lines[j])), len(lines))
    while end > idx + 1 and (lines[end - 1].strip() == "" or lines[end - 1].lstrip().startswith("#")):
        end -= 1
    return idx, end


def _write_checked(path, lines, key, ok):
    text = "\n".join(lines).rstrip("\n") + "\n"  # a later append must not join the last line (#2724)
    if not ok(parse(text).get(key)):
        raise YamlError("%s did not round-trip" % key)
    tmp = path + ".tmp"
    open(tmp, "w").write(text)
    os.replace(tmp, path)


def _lines_of(path, key):
    lines = open(path).read().split("\n")
    idx, end = _key_span(lines, key)
    if idx is None:
        while lines and lines[-1] == "":
            lines.pop()
        lines.append(key + ":")
        idx, end = len(lines) - 1, len(lines)
    return lines, idx, end


def list_add(path, key, rows):
    """Append rows to a YAML ledger's `key` list as text (comments and layout stay); parse-checked."""
    lines, idx, end = _lines_of(path, key)
    first = next((ln for ln in lines[idx + 1:end] if ln.lstrip().startswith("- ")), "")
    ind = len(first) - len(first.lstrip()) if first else 2
    if re.fullmatch(key + r":\s*\[\s*\]\s*(#.*)?", lines[idx]):
        lines[idx] = key + ":"
    lines[end:end] = dump(rows, ind)
    _write_checked(path, lines, key, lambda v: isinstance(v, list) and v[-len(rows):] == rows)


def run_ledgers(paths):
    """(path, ledger) of every run ledger in the files and directories `paths`: `*autopilot.yml` at any
    depth, so specs/<n>-<slug>/autopilot.yml and specs/quick/*.autopilot.yml. One that cannot be read
    is skipped with a warning naming it."""
    for p in paths:
        if os.path.isdir(p):
            files = sorted(os.path.join(b, n) for b, _, names in os.walk(p) for n in names if n.endswith("autopilot.yml"))
        else:
            files = [p]
        for f in files:
            try:
                doc = parse(open(f).read())
                for key in ("tokens", "phase_times", "reviews"):
                    if not all(isinstance(r, dict) for r in doc.get(key) or []):
                        raise YamlError("%s is not a list of rows" % key)
            except (YamlError, ValueError, OSError, AttributeError, TypeError) as e:
                warn_skipped(f, e)
                continue
            yield f, doc


def warn_skipped(path, why):
    print("warning: skipped %s: %s" % (path, why), file=sys.stderr)


def set_field(path, key, value):
    """Set a top-level field of a YAML ledger as text (the rest stays); parse-checked."""
    lines, idx, end = _lines_of(path, key)
    lines[idx:end] = dump({key: value})
    _write_checked(path, lines, key, lambda v: v == value)


def decision_add(path, phase, question, answer, by, evidence):
    """Append the next D<n> row to a YAML ledger's decisions; returns its id."""
    ids = [int(m.group(1)) for r in parse(open(path).read()).get("decisions") or []
           for m in [re.fullmatch(r"D(\d+)", str(r.get("id")))] if m]
    row = {"id": "D%d" % (max(ids, default=0) + 1), "phase": phase, "question": question,
           "answer": answer, "by": by, "evidence": evidence}
    list_add(path, "decisions", [row])
    return row["id"]


def link_pr(path, pr, target):
    """Link PR <pr> to milestone <target> (its `pr` line, inserted after `- id:`) or, for `design`,
    append `{pr, purpose: design, state: open}` to `prs`; as text, parse-checked. A milestone that
    is missing or already has a `pr` is an error."""
    if target == "design":
        list_add(path, "prs", [{"pr": pr, "purpose": "design", "state": "open"}])
        return
    lines, idx, end = _lines_of(path, "milestones")
    k = next((i for i in range(idx + 1, end) if re.fullmatch(r"\s*- id: %s\s*" % re.escape(target), lines[i])), None)
    if k is None:
        raise ValueError("no milestone %s" % target)
    ind = len(lines[k]) - len(lines[k].lstrip()) + 2
    stop = next((j for j in range(k + 1, end) if len(lines[j]) - len(lines[j].lstrip()) < ind), end)
    if any(re.match(r" {%d}pr:" % ind, ln) for ln in lines[k + 1:stop]):
        raise ValueError("milestone %s already has a pr" % target)
    lines.insert(k + 1, " " * ind + "pr: %d" % pr)
    _write_checked(path, lines, "milestones",
                   lambda v: any(m.get("id") == target and m.get("pr") == pr for m in v or []))


def reviews_tsv(doc):
    return "\n".join("\t".join(str(r.get(k, "")) for k in ("review", "round", "scope", "head", "verdict"))
                     for r in doc.get("reviews") or [])


def main(argv):
    if len(argv) < 2:
        print(__doc__)
        return 2
    cmd, args = argv[1], argv[2:]
    try:
        if cmd == "kinds":
            print("\n".join(kinds()))
        elif cmd in ("validate", "new", "fields", "doc") and not args:
            print("usage: schema.sh %s <kind>" % cmd, file=sys.stderr)
            return 2
        elif cmd == "validate":
            if len(args) < 2:
                print("usage: schema.sh validate <kind> <file|->", file=sys.stderr)
                return 2
            load(args[0])
            try:
                text = read_doc(args[1])
                # a JSON document (.autopilot/unit-state.json) is read as JSON, anything else as the YAML subset
                try:
                    doc = json.loads(text) if text.lstrip().startswith("{") else parse(text)
                except ValueError as e:
                    raise YamlError(str(e))
                errs = validate(args[0], doc)
            except YamlError as e:
                errs = ["invalid document: %s" % e]
            print("\n".join(errs) if errs else "valid " + args[0])
            return 1 if errs else 0
        elif cmd == "new":
            s = load(args[0])
            d = example_map(s["fields"], enums())
            for kv in args[1:]:
                k, _, v = kv.partition("=")
                if k not in s["fields"]:
                    print("invalid %s: not a field of %s" % (k, args[0]), file=sys.stderr)
                    return 1
                d[k] = _scalar(v) if v else ""
            print("\n".join(dump(d)))
        elif cmd == "fields":
            for n, sp in load(args[0])["fields"].items():
                print(n, sp["type"], "required" if sp.get("required", True) is True else "optional")
        elif cmd == "json":
            print(json.dumps(parse(read_doc(args[0]))))
        elif cmd == "doc":
            print(doc_block(args[0]))
        elif cmd == "reviews":
            print(reviews_tsv(parse(read_doc(args[0]))))
        elif cmd == "review-add":
            if len(args) != 7:
                print("usage: schema.sh review-add <ledger> <review> <round> <scope> <snapshot> <head> <verdict>", file=sys.stderr)
                return 2
            review_add(args[0], dict(zip(("review", "round", "scope", "snapshot", "head", "verdict"),
                                         [args[1], int(args[2])] + args[3:])))
        elif cmd == "decision-add":
            if len(args) != 6:
                print("usage: schema.sh decision-add <ledger> <phase> <question> <answer> <by> <evidence>", file=sys.stderr)
                return 2
            print(decision_add(*args))
        elif cmd == "escalation":
            if len(args) < 2 or args[1] not in ("clear", "set") or (args[1] == "set") != (len(args) == 3):
                print("usage: schema.sh escalation <ledger> clear | set <text>", file=sys.stderr)
                return 2
            set_field(args[0], "escalation", args[2] if args[1] == "set" else "None.")
        elif cmd == "set":
            if len(args) != 3:
                print("usage: schema.sh set <ledger> <key> <value>", file=sys.stderr)
                return 2
            set_field(args[0], args[1], args[2])
        elif cmd == "link-pr":
            if len(args) != 3 or not args[1].lstrip("#").isdigit():
                print("usage: schema.sh link-pr <ledger> <pr> <milestone-id|design>", file=sys.stderr)
                return 2
            link_pr(args[0], int(args[1].lstrip("#")), args[2])
        elif cmd == "render":
            print(render(args[0], parse(read_doc(args[1]))), end="")
        elif cmd == "receive":
            raw = read_doc(args[0])
            unit = "unknown"
            try:
                d = parse(raw)
                unit = d.get("unit", "unknown") if isinstance(d, dict) else unit
                kind = {"Q": "q", "A": "a", "DONE": done_kind(d), "CLEAR": "clear", "ORCHESTRATOR": "orchestrator",
                        "ASK_DONE": "ask-done", "STATUS": "status", "BLOCKED": "blocked", "ESC": "esc", "RESET_RESUME": "reset-resume"}.get(d.get("msg") if isinstance(d, dict) else None)
                errs = ["invalid msg: not a known message kind"] if kind is None else validate(kind, d)
            except YamlError as e:
                errs = ["invalid document: %s" % e]
            if errs:
                for e in errs:
                    print("A %s: %s" % (unit, e.split(":")[0]))
                    print("  " + e, file=sys.stderr)
                return 1
            print("ok %s %s" % (kind, unit))
        elif cmd == "drift":
            errs = drift("--fix" in args)
            print("\n".join(errs) if errs else "no drift")
            return 1 if errs else 0
        else:
            print(__doc__)
            return 2
    except KeyError as e:
        print("no schema kind %s (kinds: %s)" % (e.args[0], " ".join(kinds())), file=sys.stderr)
        return 2
    except (OSError, ValueError, YamlError) as e:
        print("schema.sh: %s" % e, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
