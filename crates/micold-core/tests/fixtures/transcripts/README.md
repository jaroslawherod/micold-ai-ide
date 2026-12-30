# Recorded transcripts

Claude Code CLI 2.1.358 (`claude -p` against a stand-in API, research.md of
`specs/3141-token-usage-dashboard`, head and R3), so the usage figures are the stand-in's.
Sanitized: `api-request*` lines are dropped; in long texts (system prompt, tool descriptions and
schemas, skill and instruction texts) each ASCII letter is `x`; message and request ids carry a
prefix (`a_`, `c_`, `t_`), except that `fork.jsonl` (a fork of `compact.jsonl`) shares `c_`.

| File | What it holds |
|---|---|
| `tools-subagent-resume.jsonl`, `subagents/` | a tool call, a background subagent, a resume |
| `compact.jsonl` | `/compact`, one preserved message |
| `fork.jsonl` | a fork of `compact` |
| `tool-reference.jsonl` | a deferred tool loaded by `tool_reference` |
| `real-sizes.json` | the sizes of 15 real conversations of pods (`token-use-check --sizes`, joined; no text), for SC-004 |

Check, from this directory (per file: requests with usage, then input, cache write, cache read, output):

```sh
python3 -I -c '
import json,glob
for f in sorted(glob.glob("**/*.jsonl",recursive=True)):
    u={}
    for l in open(f):
        r=json.loads(l)
        if r.get("type")=="assistant":
            m=r["message"];g=m["usage"]
            v=(g["input_tokens"],g["cache_creation_input_tokens"],g["cache_read_input_tokens"],g["output_tokens"])
            if any(v) and v[3]>=u.get(m["id"],(0,0,0,0))[3]: u[m["id"]]=v
    print(f,len(u),*map(sum,zip(*u.values())))
'
```

```text
compact.jsonl 4 12 1200 90051 4012
fork.jsonl 2 6 1300 45505 2013
subagents/agent-a3b6d004d8873a0df.jsonl 2 6 900 24006 2009
tool-reference.jsonl 2 6 300 45359 2003
tools-subagent-resume.jsonl 6 18 2700 151233 6027
```
