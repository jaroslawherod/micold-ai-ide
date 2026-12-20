#!/usr/bin/env python3
"""Adapter translating Antigravity `.agents/hooks.json` PreToolUse payloads to the
existing Claude Code hook scripts so guard logic lives in one place.

Modes:
  bare-cargo  -> scripts/bare-cargo-hook.sh
  gate        -> scripts/autopilot/gate-hook.sh
  read        -> scripts/autopilot/read-hook.sh
  beat        -> scripts/autopilot/context-hook.py:write_beat

Always fails open on malformed input, missing scripts, or unexpected exit codes.
"""

import importlib.util
import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
HOOKS = {
    "bare-cargo": ROOT / "scripts" / "bare-cargo-hook.sh",
    "gate": ROOT / "scripts" / "autopilot" / "gate-hook.sh",
    "read": ROOT / "scripts" / "autopilot" / "read-hook.sh",
}


def emit(obj):
    print(json.dumps(obj))
    return 0


def run_beat(cwd):
    try:
        path = ROOT / "scripts" / "autopilot" / "context-hook.py"
        spec = importlib.util.spec_from_file_location("autopilot_context_hook", path)
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        mod.write_beat(cwd)
    except Exception:
        pass
    return emit({})


def translate(mode, payload, cwd):
    tool_call = payload.get("toolCall")
    if not isinstance(tool_call, dict):
        tool_call = {}
    args = tool_call.get("args")
    if not isinstance(args, dict):
        args = {}
    if mode in ("bare-cargo", "gate"):
        cmd = args.get("CommandLine")
        if not isinstance(cmd, str):
            cmd = ""
        return {
            "tool_input": {"command": cmd, "timeout": 0, "run_in_background": False},
            "cwd": cwd,
        }
    if mode == "read":
        path = args.get("Path")
        tool_input = {"file_path": path if isinstance(path, str) else ""}
        end = args.get("EndLine")
        start = args.get("StartLine")
        if end is not None:
            try:
                tool_input["limit"] = max(1, int(end) - int(start or 1) + 1)
            except (TypeError, ValueError):
                pass
        return {"tool_input": tool_input, "cwd": cwd}
    return None


def main():
    if len(sys.argv) != 2:
        return emit({})
    mode = sys.argv[1]
    try:
        payload = json.load(sys.stdin)
    except (json.JSONDecodeError, ValueError):
        return emit({})
    if not isinstance(payload, dict):
        return emit({})

    raw_cwd = payload.get("cwd")
    workspaces = payload.get("workspacePaths")
    first_ws = workspaces[0] if isinstance(workspaces, list) and workspaces and isinstance(workspaces[0], str) else None
    cwd = raw_cwd if isinstance(raw_cwd, str) and raw_cwd else (first_ws or str(ROOT))

    if mode == "beat":
        return run_beat(cwd)

    script = HOOKS.get(mode)
    translated = translate(mode, payload, cwd)
    if not script or not os.access(script, os.X_OK) or translated is None:
        return emit({})

    run_cwd = cwd if os.path.isdir(cwd) else str(ROOT)
    timeout = 25 if mode == "gate" else 8
    try:
        res = subprocess.run(
            [str(script)],
            input=json.dumps(translated),
            text=True,
            capture_output=True,
            cwd=run_cwd,
            timeout=timeout,
        )
    except (OSError, subprocess.SubprocessError):
        return emit({})

    if res.returncode == 2:
        reason = (res.stderr or "").strip() or f"blocked by {mode} hook"
        return emit({"decision": "deny", "reason": reason})
    return emit({})


if __name__ == "__main__":
    sys.exit(main())
