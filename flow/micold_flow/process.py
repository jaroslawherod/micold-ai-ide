"""A command step as a process of its own, which leaves nothing running (contracts/runner.md, *Long commands*)."""

import os
import signal
import subprocess
import tempfile
import time
from pathlib import Path

# The variable by which a later call finds what a run left over.
RUN = "MICOLD_FLOW_RUN"
MOST_OUTPUT = 16 * 1024


class Ended(BaseException):
    """This program was told to end while the command ran."""


def run(line, folder, environment, number, seconds, grace):
    """Run `line` with `bash -c` for at most `seconds`: its exit code, None at the limit, and the end of its output."""
    signals = [signal.SIGTERM, signal.SIGINT, signal.SIGHUP]
    heard, waiting = [], False

    # Raised only while the command is waited for, and once. The command can run before `Popen` has returned: raised
    # there, nobody would know the process to end.
    def hear(number, _):
        nonlocal waiting
        heard.append(number)
        if waiting:
            waiting = False
            raise Ended(number)

    before = {one: signal.signal(one, hear) for one in signals}
    process = None
    with tempfile.TemporaryFile() as output:
        try:
            process = subprocess.Popen(["bash", "-c", line], cwd=folder, env={**environment, RUN: number}, stdin=subprocess.DEVNULL,
                                       stdout=output, stderr=subprocess.STDOUT, start_new_session=True)
            waiting = True
            if heard:
                raise Ended(heard[0])
            code = process.wait(seconds)
        except subprocess.TimeoutExpired:
            code = None
        except OSError as error:
            return 126, str(error)
        finally:
            waiting = False
            # A second signal must not cut the end short.
            for one in signals:
                signal.signal(one, signal.SIG_IGN)
            if process:
                end(number, grace, process)
            for one, handler in before.items():
                signal.signal(one, handler)
        return code, _tail(output)


def _tail(output):
    size = output.seek(0, os.SEEK_END)
    output.seek(max(0, size - MOST_OUTPUT))
    text = output.read().decode("utf-8", "replace")
    if size > MOST_OUTPUT:
        text = text.partition("\n")[2] or text
    return text.rstrip("\n")


def end(number, grace, process=None):
    """End every group that belongs to the run: first by asking, after `grace` seconds by force. That of `process` belongs to
    it whatever its processes made of their environment."""
    leader = process and process.pid
    for one in [signal.SIGTERM, signal.SIGKILL]:
        groups = _groups(number, leader)
        if process and process.poll() is None:
            groups.add(leader)
        for group in groups:
            try:
                os.killpg(group, one)
            except (ProcessLookupError, PermissionError):
                pass
        until = time.monotonic() + grace
        while (_groups(number, leader) or (process and process.poll() is None)) and time.monotonic() < until:
            time.sleep(0.02)


def _groups(number, leader):
    """The groups of the processes that have the run's number, and `leader` while a process is in it. Without `/proc` nobody
    can say."""
    found = set()
    wanted = f"{RUN}={number}".encode()
    for entry in Path("/proc").glob("[0-9]*"):
        try:
            state, _, group = (entry / "stat").read_text(encoding="utf-8", errors="replace").rpartition(")")[2].split()[:3]
            if state != "Z" and (int(group) == leader or wanted in (entry / "environ").read_bytes().split(b"\0")):
                found.add(int(group))
        except (OSError, ValueError):
            continue
    return found - {os.getpgrp()}
