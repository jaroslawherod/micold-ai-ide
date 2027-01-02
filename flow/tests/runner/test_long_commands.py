"""A command step: its variables, its limit, and what is left when it is cut off (contracts/runner.md, *Long commands*)."""

import json
import os
import signal
import subprocess
import sys
import time
import unittest
from pathlib import Path
from unittest import mock

from micold_flow import process, runner

from .stand import Stand, flow

PROGRAM = Path(__file__).resolve().parents[2] / "bin" / "micold-flow"
STOP = "stop: ask your coordinator"


def script(text, minutes=None, action="check"):
    limit = f"harness.minutes = {minutes}\n" if minutes else ""
    return flow(f'[actions.{action}]\nreplace = {{ step = "mine" }}\n',
                ("mine", {"step.toml": 'kind = "command"\nrun = "bash $MICOLD_FLOW_STEP/do.sh"\n' + limit, "do.sh": text}))


def alive(pid):
    try:
        return Path(f"/proc/{pid}/stat").read_text(encoding="utf-8").rpartition(")")[2].split()[0] != "Z"
    except FileNotFoundError:
        return False


def wait_for(found, seconds=20):
    end = time.monotonic() + seconds
    while not found():
        if time.monotonic() > end:
            raise AssertionError("waited too long")
        time.sleep(0.02)


class Variables(unittest.TestCase):
    PRINT = "env | grep ^MICOLD_FLOW_ > ../../seen; pwd >> ../../seen\n"

    def seen(self, stand):
        lines = (stand.root / "seen").read_text(encoding="utf-8").splitlines()
        return dict(line.split("=", 1) for line in lines[:-1]), lines[-1]

    def test_a_step_with_a_folder(self):
        stand = Stand(self, script(self.PRINT), more=["site"])
        stand.to("build/1")
        base = stand.head()
        stand.commit()
        stand.to("check/1")
        self.assertEqual(stand.call("run", "check/1")[0], 0)
        found, folder = self.seen(stand)
        self.assertEqual(folder, str(stand.work))
        self.assertEqual(json.loads(found.pop("MICOLD_FLOW_REPOS")), [
            {"label": "shop", "path": str(stand.work), "base": base, "head": stand.head()},
            {"label": "site", "path": str(stand.trees["site"]), "base": base, "head": base}])
        found.pop("MICOLD_FLOW_RUN")
        self.assertEqual(found, {
            "MICOLD_FLOW_TASK": "t-1", "MICOLD_FLOW_ISSUE": "acme/shop#12", "MICOLD_FLOW_COLUMN": "implement", "MICOLD_FLOW_BASE": base,
            "MICOLD_FLOW_HEAD": stand.head(), "MICOLD_FLOW_STEP": f"{stand.folder}/steps/mine"})

    def test_a_line_without_an_issue_in_another_column(self):
        stand = Stand(self, flow(f"[actions.prepare]\nreplace = {{ run = '{self.PRINT.strip()}' }}\n"), issue=None)
        stand.to("prepare/1")
        self.assertEqual(stand.call("run", "prepare/1")[0], 0)
        found = self.seen(stand)[0]
        self.assertEqual((found["MICOLD_FLOW_ISSUE"], found["MICOLD_FLOW_STEP"], found["MICOLD_FLOW_COLUMN"]), ("", "", "todo"))

    def test_the_workers_own_stay(self):
        stand = Stand(self, script('test "$HOME" = "$(cd ../..; pwd)"\n'))
        stand.to("check/1")
        self.assertEqual(stand.call("run", "check/1")[0], 0)


class Limit(unittest.TestCase):
    def test_the_timeout_of_the_call(self):
        for minutes, timeout in [(11, "690000"), (None, "1230000")]:
            stand = Stand(self, script("true\n", minutes))
            stand.to("check/1")
            self.assertIn(f"timeout {timeout}", stand.call("next")[1])

    def test_the_group_is_ended_at_the_limit(self):
        stand = Stand(self, script("echo started\nsleep 300 & echo $! > ../../child\ntrap '' TERM\nwhile true; do sleep 0.1; done\n", 1))
        stand.to("check/1")
        with mock.patch.object(runner, "MINUTE", 3), mock.patch.object(runner, "GRACE", 0.3):
            code, answer = stand.call("run", "check/1")
        self.assertEqual((code, answer.split("\n")[0]), (2, STOP))
        for text in ["check/1", "1 minutes", "started"]:
            self.assertIn(text, answer)
        self.assertFalse(alive((stand.root / "child").read_text(encoding="utf-8").strip()))

    def test_what_a_command_leaves_running_is_ended(self):
        stand = Stand(self, script("sleep 300 & echo $! > ../../child\n"))
        stand.to("check/1")
        begun = time.monotonic()
        self.assertEqual(stand.call("run", "check/1")[0], 0)
        self.assertLess(time.monotonic() - begun, 60)
        wait_for(lambda: not alive((stand.root / "child").read_text(encoding="utf-8").strip()))

    def test_what_it_leaves_with_another_environment_is_ended_too(self):
        stand = Stand(self, script("env -i sleep 300 & echo $! > ../../child\nsleep 0.5\n"))
        stand.to("check/1")
        self.assertEqual(stand.call("run", "check/1")[0], 0)
        self.assertFalse(alive((stand.root / "child").read_text(encoding="utf-8").strip()))


class CutOff(unittest.TestCase):
    def cut(self, stand, by):
        """Start the program's `run` and end it from outside; the command's process."""
        stand.to("check/1")
        child = stand.root / "child"
        child.unlink(missing_ok=True)
        run = subprocess.Popen([sys.executable, PROGRAM, "run", "check/1"], env=stand.environment(), stdout=subprocess.DEVNULL)
        wait_for(lambda: child.exists() and child.read_text(encoding="utf-8").strip())
        run.send_signal(by)
        run.wait(20)
        self.assertEqual(stand.read_journal()["running"]["id"], "check/1")
        return child.read_text(encoding="utf-8").strip()

    def hanging(self):
        return Stand(self, script("echo $$ > ../../child\nif [ ! -e ../../go ]; then sleep 300; fi\n", 11))

    def test_the_command_goes_with_the_run(self):
        for by in [signal.SIGTERM, signal.SIGINT, signal.SIGHUP]:
            child = self.cut(self.hanging(), by)
            wait_for(lambda child=child: not alive(child))

    def test_a_signal_while_the_command_is_being_started(self):
        # The command can run before `Popen` has returned; a loaded host delivers the signal there.
        stand = self.hanging()
        child = stand.root / "child"
        started = []

        class Signalled(subprocess.Popen):
            def __init__(self, *arguments, **named):
                super().__init__(*arguments, **named)
                started.append(self)
                wait_for(lambda: child.exists() and child.read_text(encoding="utf-8").strip())
                os.kill(os.getpid(), signal.SIGTERM)

        with mock.patch.object(process.subprocess, "Popen", Signalled), self.assertRaises(process.Ended):
            process.run("echo $$ > child; exec sleep 300", stand.root, dict(os.environ), "starting", 60, 0.3)
        left = alive(started[0].pid)
        if left:
            started[0].kill()
        started[0].wait()
        self.assertFalse(left)

    def test_a_command_that_was_left_over_is_ended_by_the_next_call(self):
        stand = self.hanging()
        child = self.cut(stand, signal.SIGKILL)
        self.assertTrue(alive(child))
        code, answer = stand.call("next")
        self.assertEqual((code, answer.split("\n")[0]), (0, "cut off: run it again"))
        self.assertIn("micold-flow run check/1", answer)
        self.assertIn("timeout 690000", answer)
        wait_for(lambda: not alive(child))
        self.assertEqual(stand.read_journal()["attempts"], {"check/1": 1})
        (stand.root / "go").touch()
        self.assertEqual(stand.call("run", "check/1")[0], 0)

    def test_run_at_once_after_it(self):
        stand = self.hanging()
        self.cut(stand, signal.SIGTERM)
        (stand.root / "go").touch()
        self.assertEqual(stand.call("run", "check/1")[0], 0)
        self.assertEqual(stand.read_journal()["attempts"], {"check/1": 1})

    def test_a_new_launch_is_no_attempt(self):
        stand = self.hanging()
        self.cut(stand, signal.SIGKILL)
        stand.launch = "two"
        self.assertEqual(stand.says("next"), "cut off: run it again")
        self.assertEqual(stand.read_journal()["attempts"], {})

    def test_the_third_time(self):
        stand = self.hanging()
        for _ in range(3):
            stand.launch = "one"
            self.cut(stand, signal.SIGTERM)
            answer = stand.says("next")
        self.assertEqual(answer, STOP)

    def test_a_call_that_makes_no_sense_leaves_the_command_alone(self):
        stand = self.hanging()
        stand.to("check/1")
        with subprocess.Popen([sys.executable, PROGRAM, "run", "check/1"], env=stand.environment(), stdout=subprocess.PIPE) as run:
            wait_for(lambda: (stand.root / "child").exists() and (stand.root / "child").read_text(encoding="utf-8").strip())
            before = stand.read_journal()
            for call in [["done", "check/1"], ["done", "build/1"], ["failed", "review/1", "x"], ["begin", "review/1"], ["verdict", "check/1", "clean"],
                         ["run", "build/1"], ["flow", "bug"], ["answered"], ["returned", "blue"], ["at", "nowhere"]]:
                with self.assertRaises(runner.Misuse, msg=call):
                    stand.call(*call)
            stand.call("at", "implement")
            self.assertEqual(stand.read_journal(), before)
            self.assertTrue(alive((stand.root / "child").read_text(encoding="utf-8").strip()))
            self.assertEqual(stand.says("next"), "cut off: run it again")
            run.communicate(timeout=20)

    def test_a_third_run_after_two_that_were_cut_off_says_why_it_stops(self):
        stand = self.hanging()
        for _ in range(3):
            self.cut(stand, signal.SIGTERM)
        self.assertEqual(stand.says("run", "check/1"), STOP)
        self.assertEqual(stand.says("next"), STOP)

    def test_a_run_that_another_call_ended_writes_nothing(self):
        stand = self.hanging()
        stand.to("check/1")
        run = subprocess.Popen([sys.executable, PROGRAM, "run", "check/1"], env=stand.environment(), stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        wait_for(lambda: (stand.root / "child").exists())
        self.assertEqual(stand.says("next"), "cut off: run it again")
        after = stand.read_journal()
        self.assertEqual((run.communicate(timeout=20)[0], run.returncode), (b"", 2))
        self.assertEqual(stand.read_journal(), after)


@unittest.skipIf(os.name != "posix", "a worker runs on Linux")
class Program(unittest.TestCase):
    def test_a_folder_of_the_worktree_does_not_take_its_place(self):
        stand = Stand(self)
        (stand.work / "micold_flow").mkdir()
        (stand.work / "micold_flow" / "__init__.py").write_text("raise SystemExit(7)\n", encoding="utf-8")
        done = subprocess.run([PROGRAM, "next"], cwd=stand.work, env=stand.environment(), capture_output=True, check=False)
        self.assertEqual((done.returncode, done.stderr), (0, b""))
        self.assertTrue(done.stdout.startswith(b"step ready/1 (prompt): ready\n"))
        self.assertIn(f"{PROGRAM} done ready/1".encode(), done.stdout)

    def test_a_call_that_makes_no_sense(self):
        stand = Stand(self)
        done = subprocess.run([PROGRAM, "done", "build/1"], env=stand.environment(), capture_output=True, check=False)
        self.assertEqual((done.returncode, done.stdout), (2, b""))
        self.assertTrue(done.stderr.startswith(b"micold-flow: "), done.stderr)


if __name__ == "__main__":
    unittest.main()
