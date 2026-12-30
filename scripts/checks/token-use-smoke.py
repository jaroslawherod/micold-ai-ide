"""The part of scripts/checks/token-use-smoke.sh that runs in an image, and the one that judges what it recorded.

    token-use-smoke.py run <out>     in the image, as the user of a worker pod
    token-use-smoke.py judge <out>   on the host: a line for each check, exit 1 on a FAIL

`run` starts the image's real `claude` against `micold-fake-model`, whose answers report chosen usage figures, in a
directory with a CLAUDE.md: it loads a deferred tool, lets a subagent work and ends. Then `micold-daemon token-use-check`
reads the conversation. <out> gets `check.json`, the transcript and the names of the subagents' files. This fails when a
new version of the CLI changes its files (specs/3141-token-usage-dashboard/plan.md, *M1*).

Python's standard library only.
"""

import json
import os
import shutil
import socket
import subprocess
import sys
import time
import uuid
from pathlib import Path

ROLE = "TOKEN-USE-ROLE: you are the worker of this smoke check and follow its instructions."
MODEL = "claude-sonnet-5-6"
# Per answer: input, cache write, cache read, output. All distinct, so a lost or doubled request shows in a sum.
USAGE = {"load": (11, 1000, 0, 20), "agent": (13, 200, 1000, 30), "subagent": (17, 300, 0, 40), "done": (19, 100, 1200, 50)}


def usage(name):
    input_, written, read, output = USAGE[name]
    return {"input_tokens": input_, "cache_creation_input_tokens": written, "cache_read_input_tokens": read,
            "output_tokens": output}


def rules():
    """What the model answers: the worker loads a tool, then has a subagent review, then ends."""
    load = {"tool": {"name": "ToolSearch", "input": {"query": "select:WebFetch", "max_results": 1}}}
    agent = {"tool": {"name": "Agent", "input": {
        "subagent_type": "general-purpose", "description": "Review", "prompt": "REVIEW-THIS",
        "run_in_background": False}}}
    return [
        {"last": "REVIEW-THIS", "answer": {"text": "review-answer"}, "usage": usage("subagent")},
        {"last": "review-answer", "answer": {"text": "all done"}, "usage": usage("done")},
        {"last": "tool_reference", "answer": agent, "usage": usage("agent")},
        {"last": "START-WORK", "answer": load, "usage": usage("load")},
    ]


def run(out):
    work, out = Path("/tmp/token-use-smoke"), Path(out)
    home, tree = work / "home", work / "worktree"
    home.mkdir(parents=True)
    tree.mkdir()
    (tree / "CLAUDE.md").write_text("# The project\n" + "Keep the answers short.\n" * 40, encoding="utf-8")
    script = work / "rules.json"
    script.write_text(json.dumps(rules()), encoding="utf-8")
    listener = socket.create_server(("127.0.0.1", 0))
    port = listener.getsockname()[1]
    listener.close()
    server = subprocess.Popen(["micold-fake-model", "--listen", f"127.0.0.1:{port}", "--script", str(script),
                               "--record", str(out / "requests.jsonl")])
    session = str(uuid.uuid4())
    try:
        for _ in range(100):
            try:
                socket.create_connection(("127.0.0.1", port), 1).close()
                break
            except OSError:
                time.sleep(0.1)
        env = dict(os.environ, HOME=str(home), ANTHROPIC_BASE_URL=f"http://127.0.0.1:{port}",
                   ANTHROPIC_API_KEY="sk-ant-fake", CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1",
                   ENABLE_TOOL_SEARCH="true")
        command = ["claude", "-p", "START-WORK", "--output-format", "stream-json", "--verbose", "--model", MODEL,
                   "--permission-mode", "bypassPermissions", "--session-id", session,
                   "--append-system-prompt", ROLE]
        with open(out / "claude.log", "w", encoding="utf-8") as log:
            code = subprocess.run(command, cwd=tree, env=env, stdin=subprocess.DEVNULL, stdout=log,
                                  stderr=subprocess.STDOUT, timeout=300).returncode
        print(f"claude: exit {code}", flush=True)
    finally:
        server.terminate()
        server.wait()
    found = list((home / ".claude/projects").glob(f"*/{session}.jsonl"))
    if not found:
        sys.exit("claude wrote no transcript")
    conversation = found[0]
    keep(conversation, out / "conversation.jsonl")
    subagents = sorted(p.name for p in (conversation.with_suffix("") / "subagents").glob("*.jsonl"))
    (out / "subagents.txt").write_text("".join(f"{name}\n" for name in subagents), encoding="utf-8")
    daemon = shutil.which("micold-daemon") or "/micold-daemon"
    with open(out / "check.json", "w", encoding="utf-8") as checked:
        subprocess.run([daemon, "token-use-check", str(conversation)], stdout=checked, check=True, timeout=120)


def keep(source, target):
    """A copy for the judge, who is another user: the CLI's transcript is for its owner only."""
    shutil.copyfile(source, target)
    os.chmod(target, 0o644)


def read(path):
    return path.read_text(encoding="utf-8") if path.is_file() else ""


def judge(out):
    out, failed = Path(out), []

    def check(what, held, seen=""):
        print(f"{'ok   ' if held else 'FAIL '} {what}{'' if held else f' (seen: {seen})'}")
        if not held:
            failed.append(what)

    got = json.loads(read(out / "check.json") or "{}")
    totals = got.get("totals") or {}
    want = dict(zip(("input", "written", "read", "output"), map(sum, zip(*USAGE.values()))))
    seen = {"input": totals.get("input"), "read": totals.get("read"), "output": totals.get("output"),
            "written": totals.get("write_5m", 0) + totals.get("write_1h", 0)}
    for kind, figure in want.items():
        check(f"the {kind} tokens are the {figure} that the answers report", seen[kind] == figure, seen[kind])
    lines = [json.loads(line) for line in read(out / "conversation.jsonl").splitlines() if line.strip()]
    attached = [line.get("attachment") or {} for line in lines if line.get("type") == "attachment"]
    system = "".join("".join(a.get("systemPrompt") or []) for a in attached if a.get("type") == "prompt_snapshot")
    check("the role prompt is in the system prompt of the transcript", ROLE in system, system[-200:])
    parts = got.get("parts") or {}

    def total(part):
        return (parts.get(part) or {}).get("total", 0)

    check("the CLAUDE.md is the project's instructions", total("Instructions") > 0, parts)
    check("the tools have a part", total("Tool") > 0, parts)
    check("a loaded tool stands in the transcript", any('"tool_reference"' in json.dumps(line) for line in lines),
          "no tool_reference")
    subagents = read(out / "subagents.txt").split()
    check("the subagent has a file of its own", bool(subagents), "none")
    print(f"token-use-smoke: {len(failed)} check(s) failed" if failed else "token-use-smoke: every check passed")
    return 1 if failed else 0


def main(argv):
    if len(argv) == 3 and argv[0] == "keep":
        keep(argv[1], argv[2])
        return 0
    if len(argv) == 2 and argv[0] == "run":
        return run(argv[1])
    if len(argv) == 2 and argv[0] == "judge":
        return judge(argv[1])
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
