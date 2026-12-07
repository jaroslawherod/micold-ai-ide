# Contract: `preflight.sh` output

```
PREFLIGHT-FAILED this environment cannot run the flow, because:
  - missing tool jq: needed by scripts/autopilot/supervisor.sh to read PR state; install: apt-get install jq
  - missing tool uptime: needed by supervisor.sh for the load check; install: apt-get install procps
```

- One line per missing tool: name, what needs it, install hint. The "what needs it" and "hint" text live in the script's table keyed by tool name; the tool set comes from the list.
- `mise` missing: the line says it runs the repository's `mise run` tasks; no `mise.toml` trust problem and no `cargo` line follow.
- `mise` present, `cargo` absent: no `cargo` line.
- Identity: problem only when `git -c user.useConfigOnly=true var GIT_AUTHOR_IDENT` fails.
- `PREFLIGHT-OK` and exit 0 when nothing is wrong; exit 1 otherwise.
