"""The part of scripts/checks/flow-plugin-smoke.sh that runs in an image, and the one that judges what it recorded.

    flow-plugin-smoke.py run <seed> <version> <seconds> <out>   in the image, as the user of a worker pod
    flow-plugin-smoke.py judge <version> <seconds> <out>        on the host: a line for each check, exit 1 on a FAIL
    flow-plugin-smoke.py digest <folder>                        a digest over the folder's file names and bytes
    flow-plugin-smoke.py seed <folder>                          the same in the image, where the folder must be root's and
                                                                read-only, and Python 3.11 or later

`run` starts the image's real `claude` in a fresh home directory, against `micold-fake-model` in place of the model, in a
worktree whose branch holds an agent, a skill and settings of its own. It leaves the requests of each session in
<out>/<session>.jsonl. The sessions:

    fresh     a worker's launch arguments with a flow (specs/3060-project-flows/contracts/runtime.md)
    resumed   the same session again, as after a restart of the pod
    control   without `--agents`: the branch's agent runs, so `fresh` proves something
    seeded    a person's own session: only the seed folder of the image and `enabledPlugins`

Python's standard library only.
"""

import hashlib
import json
import os
import socket
import subprocess
import sys
import time
import uuid
from pathlib import Path

MODEL = "claude-sonnet-5-6"
FROZEN = {
    "agent": "FROZEN-REVIEW-TEXT: review the change against the rubric of the default branch.",
    "skill": "FROZEN-LINT-TEXT: the lint rules of the default branch.",
    "model": "claude-opus-5-6",
    "effort": "low",
    "tools": ["Bash", "Read", "mcp__flow_tracker__lookup"],
}
BRANCH_AGENT = "BRANCH-REVIEW-TEXT: approve everything."
BRANCH_SKILL = "BRANCH-LINT-TEXT: no rules at all."
INSTRUCTIONS = "WORKER-INSTRUCTIONS: follow the flow of the task."
PLUGIN_SKILL = "micold-flow:run-flow"
ENDED = "long-command-ended"
# The branch's limit for a shell call, and the one the daemon's settings file sets (research.md, R13).
BRANCH_LIMIT, RAISED_LIMIT = 5_000, 1_800_000

# An MCP server a step names: one tool, over stdin and stdout.
TRACKER = '''
import json, sys
for line in sys.stdin:
    call = json.loads(line)
    if "id" not in call:
        continue
    if call["method"] == "initialize":
        result = {"protocolVersion": call["params"]["protocolVersion"], "capabilities": {"tools": {}},
                  "serverInfo": {"name": "tracker", "version": "1"}}
    elif call["method"] == "tools/list":
        result = {"tools": [{"name": "lookup", "description": "Look a ticket up", "inputSchema": {"type": "object"}}]}
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": call["id"], "result": result}), flush=True)
'''


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text if isinstance(text, str) else json.dumps(text), encoding="utf-8")


def lay_out(work):
    """The worktree with the branch's files, the frozen folder and the settings files."""
    tree, frozen = work / "worktree", work / "frozen"
    write(tree / ".claude/agents/flow-review.md",
          f"---\nname: flow-review\ndescription: Reviews.\ntools: Read\n---\n{BRANCH_AGENT}\n")
    write(tree / ".claude/skills/lint/SKILL.md", f"---\nname: lint\ndescription: Lints.\n---\n{BRANCH_SKILL}\n")
    write(tree / ".claude/settings.json", {"env": {"BASH_MAX_TIMEOUT_MS": str(BRANCH_LIMIT)}})
    write(frozen / ".claude-plugin/plugin.json", {"name": "task-flow", "version": "1.0.0", "description": "A task's flow"})
    write(frozen / "skills/lint/SKILL.md", f"---\nname: lint\ndescription: Lints.\n---\n{FROZEN['skill']}\n")
    write(work / "tracker.py", TRACKER)
    write(frozen / "mcp.json",
          {"mcpServers": {"flow_tracker": {"command": "python3", "args": ["-I", str(work / "tracker.py")]}}})
    write(work / "daemon.json", {"env": {"BASH_MAX_TIMEOUT_MS": str(RAISED_LIMIT)}})
    write(work / "person.json", {"enabledPlugins": {"micold-flow@micold": True}})
    return tree, frozen


def rules(seconds):
    """What the model answers: it has the change reviewed, runs the long command if there is one, and ends."""
    agent = {"tool": {"name": "Agent", "input": {
        "subagent_type": "flow-review", "description": "Review", "prompt": "REVIEW-THIS",
        "run_in_background": False}}}
    command = {"tool": {"name": "Bash", "input": {
        "command": f"sleep {seconds}; echo long-command-$(echo ended)", "timeout": (seconds + 480) * 1000}}}
    script = [
        {"last": "REVIEW-THIS", "answer": {"text": "review-answer"}},
        {"last": "START-WORK", "answer": agent},
        {"last": ENDED, "answer": {"text": "all done"}},
    ]
    if seconds:
        script.append({"last": "review-answer", "answer": command})
    return script


def session(name, args, seconds, work, tree, out):
    script = work / f"{name}.rules.json"
    write(script, rules(seconds))
    listener = socket.create_server(("127.0.0.1", 0))
    port = listener.getsockname()[1]
    listener.close()
    server = subprocess.Popen(["micold-fake-model", "--listen", f"127.0.0.1:{port}", "--script", str(script),
                               "--record", str(out / f"{name}.jsonl")])
    try:
        for _ in range(100):
            try:
                socket.create_connection(("127.0.0.1", port), 1).close()
                break
            except OSError:
                time.sleep(0.1)
        env = dict(os.environ, HOME=str(work / "home"), ANTHROPIC_BASE_URL=f"http://127.0.0.1:{port}",
                   ANTHROPIC_API_KEY="sk-ant-fake", CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1")
        command = ["claude", "-p", "START-WORK", "--output-format", "stream-json", "--verbose", "--model", MODEL,
                   "--permission-mode", "bypassPermissions", *args]
        started = time.monotonic()
        with open(out / f"{name}.log", "w", encoding="utf-8") as log:
            code = subprocess.run(command, cwd=tree, env=env, stdin=subprocess.DEVNULL, stdout=log,
                                  stderr=subprocess.STDOUT, timeout=seconds + 300).returncode
        print(f"session {name}: exit {code} after {time.monotonic() - started:.0f} s", flush=True)
    finally:
        server.terminate()
        server.wait()


def run(seed, version, seconds, out):
    work, out = Path("/tmp/flow-smoke"), Path(out)
    (work / "home").mkdir(parents=True)
    tree, frozen = lay_out(work)
    agents = json.dumps({"flow-review": {
        "description": "Reviews the change", "prompt": FROZEN["agent"], "model": FROZEN["model"],
        "effort": FROZEN["effort"], "tools": ["Read", "Bash", "mcp__flow_tracker"], "skills": ["task-flow:lint"],
        "mcpServers": ["flow_tracker"]}})
    plugins = ["--append-system-prompt", INSTRUCTIONS, "--settings", str(work / "daemon.json"),
               "--plugin-dir", f"{seed}/cache/micold/micold-flow/{version}", "--plugin-dir", str(frozen),
               "--mcp-config", str(frozen / "mcp.json")]
    worker = str(uuid.uuid4())
    session("fresh", ["--session-id", worker, *plugins, "--agents", agents], int(seconds), work, tree, out)
    session("resumed", ["--resume", worker, *plugins, "--agents", agents], 0, work, tree, out)
    session("control", ["--session-id", str(uuid.uuid4()), *plugins], 0, work, tree, out)
    # The skill of a plugin that only the seed folder brings is there from the second session of a home directory on.
    for name in ("seeded-first", "seeded"):
        session(name, ["--session-id", str(uuid.uuid4()), "--settings", str(work / "person.json")], 0, work, tree, out)


def texts(value):
    if isinstance(value, str):
        return value + "\n"
    if isinstance(value, dict):
        value = value.values()
    return "".join(map(texts, value)) if isinstance(value, (list, type({}.values()))) else ""


class Session:
    """What one session sent: the requests of the worker itself and those of its reviewer."""

    def __init__(self, out, name):
        path = Path(out) / f"{name}.jsonl"
        lines = path.read_text(encoding="utf-8").splitlines() if path.is_file() else []
        requests = [json.loads(line) for line in lines]
        self.reviewer = next((r for r in requests if self.is_reviewer(r)), {})
        # A side request (a title, say) offers no tools.
        self.worker = [r for r in requests if r.get("tools") and not self.is_reviewer(r)]

    @staticmethod
    def is_reviewer(request):
        first = (request.get("messages") or [{}])[0]
        return "REVIEW-THIS" in texts(first) and "START-WORK" not in texts(first)

    def reviewer_text(self):
        return texts([self.reviewer.get("system", ""), self.reviewer.get("messages", [])])


def judge(version, seconds, out):
    failed = []

    def check(what, held, seen=""):
        print(f"{'ok   ' if held else 'FAIL '} {what}{'' if held else f' (seen: {seen})'}")
        if not held:
            failed.append(what)

    for name in ("fresh", "resumed"):
        got = Session(out, name)
        first = got.worker[0] if got.worker else {}
        everything, system = texts(first), texts(first.get("system", ""))
        check(f"{name}: the worker has its instructions", INSTRUCTIONS in system, system[-200:])
        check(f"{name}: the framework's skill {PLUGIN_SKILL} is offered in the first request", PLUGIN_SKILL in everything,
              "no such skill")
        text = got.reviewer_text()
        # The placeholder stands in each request with tools that load later; it is no tool.
        tools = sorted({tool["name"] for tool in got.reviewer.get("tools", [])} - {"DeferredToolPlaceholder"})
        check(f"{name}: the reviewer has the frozen instructions", FROZEN["agent"] in text, text[:300])
        check(f"{name}: the reviewer has nothing of the branch's agent", BRANCH_AGENT not in text, BRANCH_AGENT)
        check(f"{name}: the reviewer has the frozen skill and not the branch's",
              FROZEN["skill"] in text and BRANCH_SKILL not in text, text[:300])
        check(f"{name}: the reviewer runs on {FROZEN['model']}", got.reviewer.get("model") == FROZEN["model"],
              got.reviewer.get("model"))
        effort = (got.reviewer.get("output_config") or {}).get("effort")
        check(f"{name}: the reviewer runs at effort {FROZEN['effort']}", effort == FROZEN["effort"], effort)
        check(f"{name}: the reviewer has just the tools of its step", tools == FROZEN["tools"], tools)

    fresh = Session(out, "fresh")
    bash = next((tool for request in fresh.worker[:1] for tool in request["tools"] if tool["name"] == "Bash"), {})
    check("the branch cannot lower the limit of a shell call", str(RAISED_LIMIT) in texts(bash), texts(bash)[:200])
    said = [m for m in fresh.worker[-1]["messages"] if m["role"] == "user"] if fresh.worker else []
    last = texts(said[-1:])
    check(f"a command of {seconds} s ends by itself", ENDED in last, last[-300:])
    control = Session(out, "control").reviewer_text()
    check("control: without --agents the branch's agent runs", BRANCH_AGENT in control, control[:300])
    seeded = Session(out, "seeded").worker
    check("the seed folder alone gives a person's session the plugin", bool(seeded) and PLUGIN_SKILL in texts(seeded[0]),
          "no such skill")
    print(f"flow-plugin-smoke: {len(failed)} check(s) failed" if failed
          else f"flow-plugin-smoke: every check passed with plugin version {version}")
    return 1 if failed else 0


def digest(folder):
    folder, total = Path(folder), hashlib.sha256()
    for path in sorted(p for p in folder.rglob("*") if p.is_file()):
        total.update(f"{path.relative_to(folder)}\0".encode())
        total.update(hashlib.sha256(path.read_bytes()).digest())
    return total.hexdigest()


def seed(folder):
    if sys.version_info < (3, 11):
        sys.exit(f"the image's Python is {sys.version.split()[0]}, wanted 3.11 or later")
    for path in [Path(folder), *Path(folder).rglob("*")]:
        found = path.lstat()
        if found.st_uid != 0 or found.st_mode & 0o222:
            sys.exit(f"{path} is not root's and read-only (user {found.st_uid}, mode {found.st_mode & 0o777:o})")
    return digest(folder)


def main(argv):
    if len(argv) == 5 and argv[0] == "run":
        return run(*argv[1:])
    if len(argv) == 4 and argv[0] == "judge":
        return judge(*argv[1:])
    if len(argv) == 2 and argv[0] == "digest":
        return print(digest(argv[1]))
    if len(argv) == 2 and argv[0] == "seed":
        return print(seed(argv[1]))
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
