"""Runs shell lines inside a session, for the kind suites (#2816).

A task's token socket answers only what descends from its session, so a line run with a copy of the
session's environment is refused. The CLI starts `hook` itself (a SessionStart hook in its user
settings, which needs no sign-in); it detaches, stays below the session and runs the lines `run`
leaves for it. Only the start of a line is the harness's: directory, environment and descent are the
session's own.
"""

import fnmatch
import glob
import json
import os
import subprocess
import sys
import time

ROOT = "/tmp/session-runner"
CLI = b"--mcp-config"


def argv(pid):
    try:
        with open(f"/proc/{pid}/cmdline", "rb") as f:
            return f.read().split(b"\0")
    except OSError:
        return []


def stat(pid):
    """The parent and the start time of `pid`, or None once it is gone."""
    try:
        with open(f"/proc/{pid}/stat") as f:
            fields = f.read().rpartition(")")[2].split()
    except OSError:
        return None
    return None if fields[0] == "Z" else (int(fields[1]), fields[19])


def place(pid):
    found = stat(pid)
    return found and f"{ROOT}/{pid}-{found[1]}"


def write(path, text):
    with open(path + ".new", "w") as f:
        f.write(text)
    os.rename(path + ".new", path)


def install():
    """Adds the hook to the user's settings, which may hold others."""
    home = os.environ.get("CLAUDE_CONFIG_DIR") or os.path.expanduser("~/.claude")
    os.makedirs(home, exist_ok=True)
    script = os.path.join(home, "session_runner.py")
    with open(__file__) as f:
        write(script, f.read())
    path = os.path.join(home, "settings.json")
    try:
        with open(path) as f:
            settings = json.load(f)
    except FileNotFoundError:
        settings = {}
    command = f"python3 {script} hook"
    entries = settings.setdefault("hooks", {}).setdefault("SessionStart", [])
    if command not in json.dumps(entries):
        entries.append({"hooks": [{"type": "command", "command": command}]})
        write(path, json.dumps(settings))
    print("installed")


def hook():
    cli = os.getppid()
    while CLI not in argv(cli):
        found = stat(cli)
        if not found or found[0] <= 1:
            return
        cli = found[0]
    at = place(cli)
    # A second start of the same process (a resume or a compaction): its runner is there.
    try:
        os.makedirs(at)
    except FileExistsError:
        return
    if os.fork():
        return
    os.setsid()
    if os.fork():
        os._exit(0)
    null = os.open(os.devnull, os.O_RDWR)
    for fd in range(3):
        os.dup2(null, fd)
    cwd = os.getcwd()
    write(f"{at}/ready", "")
    while place(cli) == at:
        for line in sorted(glob.glob(f"{at}/*.line")):
            with open(line) as f:
                text = f.read()
            os.remove(line)
            done = subprocess.run(["sh", "-c", text], cwd=cwd, stdin=subprocess.DEVNULL,
                                  stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            write(line[: -len("line")] + "out",
                  f"{done.stdout.decode(errors='replace')}\nrc={done.returncode}")
        time.sleep(0.1)


def session(chosen):
    """The place of the session whose CLI `chosen` picks, once its runner is ready."""
    for pid in filter(str.isdigit, os.listdir("/proc")):
        if CLI in argv(pid) and chosen(pid):
            at = place(pid)
            if at and os.path.exists(f"{at}/ready"):
                return at
    return None


def run(kind, which, line):
    def chosen(pid):
        if kind == "binding":
            return which.encode() in argv(pid)
        try:
            return fnmatch.fnmatch(os.readlink(f"/proc/{pid}/cwd"), which)
        except OSError:
            return False

    until = time.time() + 60
    while not (at := session(chosen)):
        if time.time() > until:
            sys.exit(f"no session with {kind} {which} has a runner")
        time.sleep(0.2)
    name = f"{at}/{os.getpid()}-{time.time_ns()}"
    write(f"{name}.line", line)
    while not os.path.exists(f"{name}.out"):
        if not os.path.exists(at) or time.time() > until + 240 or not session(chosen):
            sys.exit("the session ended, or the line did not")
        time.sleep(0.1)
    with open(f"{name}.out") as f:
        print(f.read())


{"install": install, "hook": hook, "run": run}[sys.argv[1]](*sys.argv[2:])
