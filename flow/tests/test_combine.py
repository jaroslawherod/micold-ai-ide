"""Three layers into one flow, and the bundle of contracts/bundle.md."""

import json
import os
import unittest
from unittest import mock

from micold_flow import combine as module
from micold_flow.combine import combine
from micold_flow.files import RELEASE, digest

from .support import FLOW, HEAD, RUBRIC, WORKER, action, combined, project, step

ORDER = ["ready", "choose-flow", "prepare", "write-plan", "review-plan", "build", "check", "review", "open-pr", "on-red",
         "on-changes", "on-conflict", "hand-off"]


def names(result, name):
    return [(s["part"], s["layer"], s["name"]) for s in action(result, name)["steps"]]


class Preset(unittest.TestCase):
    def test_a_project_without_files_gets_every_action_of_the_preset(self):
        result = combined(self, {})
        self.assertEqual([a["action"] for a in result.bundle["actions"]], ORDER)
        columns = ["todo"] * 3 + ["plan"] * 2 + ["implement"] * 7 + ["done"]
        self.assertEqual([a["column"] for a in result.bundle["actions"]], columns)
        empty = [a["action"] for a in result.bundle["actions"] if not a["steps"]]
        self.assertEqual(empty, ["choose-flow", "prepare", "review-plan", "check"])
        self.assertEqual(result.warnings, [])

    def test_only_version_and_preset_change_nothing(self):
        self.assertEqual(combined(self, {FLOW: HEAD}).bundle, combined(self, {}).bundle)

    def test_the_review_is_a_fresh_agent_and_the_rest_the_conversation(self):
        runs = {s["name"]: s["runs"] for a in combined(self, {}).bundle["actions"] for s in a["steps"]}
        self.assertEqual({name for name, where in runs.items() if where == "agent"}, {"review"})
        self.assertEqual(set(runs.values()), {"agent", "conversation"})

    def test_the_default_steps_name_no_tool_but_git_github_and_claude_code(self):
        files = combined(self, {}).bundle["files"]
        text = "\n".join(f["text"] for name, f in files.items() if name.startswith("defaults/")).lower()
        self.assertNotRegex(text, r"\b(cargo|npm|pytest|rust|python|make test|micold|mise)\b")

    def test_ready_asks_of_a_brief_only_that_it_says_what_is_to_be_done(self):
        text = " ".join(combined(self, {}).bundle["files"]["defaults/ready/instructions.md"]["text"].split())
        self.assertIn("a goal, a scope and acceptance lines", text)
        self.assertIn("Without an issue, read the brief. It is ready when it says what is to be done", text)


class Layers(unittest.TestCase):
    def test_before_and_after_run_framework_preset_project(self):
        layers = {"framework": {"review": {"before": [{"run": "f1"}], "after": [{"run": "f2"}]}},
                  "preset": {"review": {"default": {"step": "review"}, "before": [{"run": "p1"}], "after": [{"run": "p2"}]}}}
        flow = HEAD + '[actions.review]\nbefore = [{ run = "a" }, { run = "b" }]\nafter = [{ run = "c" }]\n'
        with mock.patch.object(module, "layers", lambda: layers):
            result = combined(self, {FLOW: flow})
        self.assertEqual(names(result, "review"), [
            ("before", "framework", "f1"), ("before", "preset", "p1"), ("before", "project", "a"), ("before", "project", "b"),
            ("default", "preset", "review"),
            ("after", "framework", "f2"), ("after", "preset", "p2"), ("after", "project", "c")])
        self.assertEqual([s["id"] for s in action(result, "review")["steps"]], [f"review/{n}" for n in range(1, 9)])

    def test_replace_takes_the_place_of_the_default(self):
        result = combined(self, {FLOW: HEAD + '[actions.review]\nreplace = { run = "make lint" }\nbefore = [{ run = "a" }]\n'})
        self.assertEqual(names(result, "review"), [("before", "project", "a"), ("replace", "project", "make lint")])

    def test_replace_with_a_condition_keeps_the_default_for_when_it_does_not_match(self):
        result = combined(self, {FLOW: HEAD + '[actions.review]\nreplace = { run = "x", labels = ["docs"] }\n'})
        self.assertEqual(names(result, "review"), [("replace", "project", "x"), ("default", "preset", "review")])

    def test_skip_keeps_before_and_after(self):
        flow = HEAD + '[actions.review]\nskip = " too small "\nbefore = [{ run = "a" }]\nafter = [{ run = "b" }]\n'
        result = combined(self, {FLOW: flow})
        self.assertEqual(names(result, "review"), [("before", "project", "a"), ("after", "project", "b")])
        self.assertEqual(action(result, "review")["skipped"], "too small")

    def test_a_default_step_by_name(self):
        result = combined(self, {FLOW: HEAD + '[actions.check]\nafter = [{ step = "micold-flow:review" }]\n'})
        first, second = action(result, "check")["steps"][0], action(result, "review")["steps"][0]
        self.assertEqual((first["name"], first["layer"], first["agent"]), ("micold-flow:review", "framework", "micold-flow-review"))
        self.assertEqual(first["digest"], second["digest"])

    def test_conditions(self):
        flow = HEAD + '[actions.check]\nafter = [{ run = "x", paths = ["a/**"], labels = ["Docs"], flow = "default" }, { run = "y" }]\n'
        steps = action(combined(self, {FLOW: flow}), "check")["steps"]
        self.assertEqual(steps[0]["when"], {"paths": ["a/**"], "labels": ["Docs"], "flow": "default"})
        self.assertEqual(steps[1]["when"], {"paths": [], "labels": [], "flow": None})

    def test_a_flow_of_the_projects_own_needs_its_own_choose_flow(self):
        flow = HEAD + '[actions.choose-flow]\nreplace = { step = "pick" }\n[actions.review]\nafter = [{ run = "x", flow = "feature" }]\n'
        combined(self, {FLOW: flow, **step("pick", {"step.toml": 'kind = "prompt"\ninstructions = "i.md"\n', "i.md": "Pick.\n"})})


REVIEW = HEAD + '[actions.review]\nreplace = { step = "mine" }\n'
SKILL = {".claude/skills/lint/SKILL.md": "Lint.\n", ".claude/skills/lint/rules.txt": "one\n"}


def agent(result, name="flow-mine"):
    return json.loads(result.bundle["agents"])[name]


class Steps(unittest.TestCase):
    def one(self, toml, more=None, files=None, **options):
        result = combined(self, {FLOW: REVIEW, **step("mine", {"step.toml": toml, "text.md": "Text.\n", **(more or {})}), **(files or {})}, **options)
        return result, action(result, "review")["steps"][0]

    def test_a_command(self):
        _, got = self.one('kind = "command"\nrun = "$MICOLD_FLOW_STEP/run.sh"\nenv = ["A"]\nharness.minutes = 7\n', {"run.sh": "x"})
        self.assertEqual((got["runs"], got["run"], got["minutes"], got["folder"], got["env"], got["agent"]),
                         ("process", "$MICOLD_FLOW_STEP/run.sh", 7, "steps/mine", ["A"], None))

    def test_the_time_of_what_states_none(self):
        self.assertEqual(self.one('kind = "command"\nrun = "x"\n')[1]["minutes"], 20)
        self.assertEqual(self.one('kind = "prompt"\ninstructions = "text.md"\n')[1]["minutes"], 30)

    def test_a_prompt_runs_in_the_conversation_until_the_harness_states_more_than_minutes(self):
        prompt = 'kind = "prompt"\ninstructions = "text.md"\n'
        for more in ["", "harness.minutes = 3\n", "[harness]\n"]:
            result, got = self.one(prompt + more)
            self.assertEqual((got["runs"], got["read"], got["agent"]), ("conversation", "steps/mine/text.md", None), more)
            self.assertNotIn("flow-mine", json.loads(result.bundle["agents"]))
        result, got = self.one(prompt + 'harness.model = "claude-opus-5-6"\n')
        self.assertEqual((got["runs"], got["agent"]), ("agent", "flow-mine"))
        self.assertEqual(agent(result)["tools"], ["Read", "Grep", "Glob", "Bash", "Edit", "Write"])
        self.assertEqual(agent(result)["model"], "claude-opus-5-6")
        self.assertNotIn("effort", agent(result))

    def test_a_review_that_states_only_a_rubric(self):
        result, got = self.one('kind = "review"\nrubric = "text.md"\n')
        self.assertEqual((got["runs"], got["minutes"]), ("agent", 30))
        self.assertEqual(agent(result), {"description": "Step mine of the task's flow (review)", "prompt": "Text.\n",
                                         "tools": ["Read", "Grep", "Glob", "Bash"]})

    def test_a_review_with_all_of_the_harness(self):
        toml = ('kind = "review"\nrubric = "text.md"\n[harness]\nmodel = "m"\neffort = "low"\nskills = ["lint"]\nminutes = 5\n'
                'tools = ["Read", "mcp__tracker__find"]\nmcp = ["tracker", "wiki", "micold"]\n')
        servers = {"tracker": {"command": "t"}, "wiki": {"url": "w"}, "unused": {"command": "${SECRET}"}}
        result, _ = self.one(toml, files={**SKILL, ".mcp.json": json.dumps({"mcpServers": servers})})
        self.assertEqual(agent(result), {
            "description": "Step mine of the task's flow (review)", "prompt": "Text.\n", "model": "m", "effort": "low",
            "tools": ["Read", "mcp__flow_tracker__find", "mcp__flow_wiki", "mcp__micold"],
            "skills": ["task-flow:lint"], "mcpServers": ["flow_tracker", "flow_wiki", "micold"]})
        self.assertEqual(result.bundle["mcp"], {"flow_tracker": {"command": "t"}, "flow_wiki": {"url": "w"}})
        self.assertEqual(result.bundle["files"]["skills/lint/rules.txt"], {"text": "one\n", "executable": False})
        self.assertEqual(result.variables, [])

    def test_a_server_named_twice_gives_no_more_tools(self):
        servers = {"t": {"command": "t"}, "t__u": {"command": "u"}}
        toml = 'kind = "review"\nrubric = "text.md"\n[harness]\ntools = ["mcp__t__a", "mcp__t__u__b", "Read"]\nmcp = ["t", "t__u", "t"]\n'
        result, _ = self.one(toml, files={".mcp.json": json.dumps({"mcpServers": servers})})
        self.assertEqual(agent(result)["tools"], ["mcp__flow_t__a", "mcp__flow_t__u__b", "Read"])
        self.assertEqual(agent(result)["mcpServers"], ["flow_t", "flow_t__u"])

    def test_a_skill_in_the_conversation_and_as_an_agent(self):
        _, got = self.one('kind = "skill"\nskill = "lint"\n', files=SKILL)
        self.assertEqual((got["runs"], got["skill"]), ("conversation", "task-flow:lint"))
        result, got = self.one('kind = "skill"\nskill = "lint"\nharness.effort = "low"\n', files=SKILL)
        self.assertEqual(agent(result)["skills"], ["task-flow:lint"])
        self.assertEqual(agent(result)["prompt"], "Do what the skill task-flow:lint says.\n")

    def test_the_digest_holds_the_folder_and_the_skills(self):
        toml = 'kind = "skill"\nskill = "lint"\n'
        _, first = self.one(toml, {"run.sh": "a"}, SKILL)
        _, same = self.one(toml, {"run.sh": "a"}, SKILL)
        _, script = self.one(toml, {"run.sh": "b"}, SKILL)
        _, skill = self.one(toml, {"run.sh": "a"}, {**SKILL, ".claude/skills/lint/rules.txt": "two\n"})
        self.assertEqual(first["digest"], same["digest"])
        self.assertEqual(len({first["digest"], script["digest"], skill["digest"]}), 3)

    def test_the_digest_can_be_made_from_the_frozen_folder(self):
        result, got = self.one('kind = "skill"\nskill = "lint"\n', {"run.sh": "a", "b": b"\xff"}, SKILL)
        self.assertEqual(digest(got, result.bundle["files"]), got["digest"])
        changed = {**result.bundle["files"], "steps/mine/run.sh": {"text": "a", "executable": True}}
        self.assertNotEqual(digest(got, changed), got["digest"])


class Variables(unittest.TestCase):
    FILES = {FLOW: REVIEW, **step("mine", {**RUBRIC, "step.toml": RUBRIC["step.toml"] + 'env = ["A", "B"]\nharness.mcp = ["t"]\n'}),
             ".mcp.json": '{"mcpServers": {"t": {"command": "x",\n "env": {"K": "${C}", "D": "${D:-none}", "A": "${A}"}}}}'}

    def test_what_a_worker_needs(self):
        self.assertEqual(combined(self, self.FILES).variables, ["A", "B", "C"])

    def test_what_a_worker_lacks_is_a_mistake(self):
        result = combine(project(self, self.FILES), variables={"A"})
        self.assertEqual([(m.file, m.line, m.reason) for m in result.mistakes], [
            (".mcp.json", 2, 'a worker has no variable "C"'),
            (".micold/flow/steps/mine/step.toml", 3, 'a worker has no variable "B"')])

    def test_what_a_worker_has(self):
        combined(self, self.FILES, variables={"A", "B", "C"})


class WorkerPrompt(unittest.TestCase):
    def test_none(self):
        for files in [{}, {WORKER: " \n"}]:
            self.assertEqual(combined(self, files).bundle["worker_prompt"], {"form": "none", "text": ""})

    def test_an_addition_comes_with_the_flow(self):
        bundle = combined(self, {WORKER: "\nBe kind to {{project}}.\n", FLOW: HEAD}).bundle
        self.assertEqual(bundle["worker_prompt"], {"form": "addition", "text": "Be kind to {{project}}."})
        self.assertEqual(len(bundle["actions"]), 13)

    def test_a_replacement_leaves_only_the_hand_off(self):
        bundle = combined(self, {WORKER: "<!-- micold: replace -->\nYou work on {{ task }}.\n"}).bundle
        self.assertEqual(bundle["worker_prompt"], {"form": "replacement", "text": "You work on {{ task }}."})
        self.assertEqual([a["action"] for a in bundle["actions"]], ["hand-off"])
        self.assertEqual({name.split("/")[1] for name in bundle["files"] if name.startswith("defaults/")}, {"hand-off"})


class Index(unittest.TestCase):
    def test_each_action_stands_once_with_its_steps(self):
        flow = HEAD + '[actions.check]\nreplace = { run = "make | test", paths = ["src/**"] }\n[actions.review]\nskip = "small"\n'
        index = combined(self, {FLOW: flow}).bundle["index"]
        for name in ORDER:
            self.assertEqual(index.count(f"| `{name}` |"), int(name != "hand-off"), name)
        self.assertIn("make \\| test", index)
        self.assertIn("skipped: small", index)
        self.assertIn("src/**", index)
        self.assertIn("micold-flow:run-flow", index)

    def test_the_hand_off_is_the_runtimes_until_it_runs_as_the_flow_says(self):
        """Its text describes it, so the index does not: each action once."""
        for files in [{}, {WORKER: "<!-- micold: replace -->\nx\n"}]:
            result = combined(self, files)
            self.assertNotIn("hand-off", result.bundle["index"])
            self.assertEqual(action(result, "hand-off")["column"], "done")


class HandOff(unittest.TestCase):
    def test_each_entry_is_a_mistake(self):
        flow = HEAD + '''[actions.hand-off]
before = [{ run = "a" }]
replace = { run = "b" }
after = [
  { run = "c" },
  { run = "d" },
]
'''
        found = combine(project(self, {FLOW: flow})).mistakes
        self.assertEqual([(m.line, m.where, m.reason) for m in found],
                         [(line, "hand-off", "hand-off cannot be changed yet") for line in (4, 5, 6)])

    def test_a_table_without_an_entry_is_none(self):
        combined(self, {FLOW: HEAD + "[actions.hand-off]\n"})


class Bundle(unittest.TestCase):
    def test_every_byte(self):
        files = {FLOW: HEAD + '[actions.check]\nreplace = { run = "make test" }\n[actions.review]\nreplace = { step = "mine" }\n',
                 **step("mine", {"step.toml": 'kind = "review"\nrubric = "r.md"\n', "r.md": 'Say "nö".\n', "x.sh": "", "b": b"\xff"})}
        root = project(self, files)
        os.chmod(root / ".micold/flow/steps/mine/x.sh", 0o755)
        result = combine(root, commit="c0ffee")
        bundle = result.bundle
        self.assertEqual(result.text(), json.dumps(bundle, ensure_ascii=False, separators=(",", ":")))
        self.assertEqual(list(bundle), ["format", "framework", "release", "commit", "preset", "worker_prompt", "index", "actions",
                                        "agents", "mcp", "files", "warnings"])
        self.assertEqual((bundle["format"], bundle["framework"], bundle["release"], bundle["commit"], bundle["preset"]),
                         (1, 1, RELEASE, "c0ffee", "light"))
        self.assertEqual(bundle["agents"], '{"flow-mine":{"description":"Step mine of the task\'s flow (review)",'
                                           '"prompt":"Say \\"nö\\".\\n","tools":["Read","Grep","Glob","Bash"]}}')
        check = action(result, "check")
        self.assertRegex(check["steps"][0]["digest"], "^sha256:[0-9a-f]{64}$")
        self.assertEqual(check, {
            "action": "check", "column": "implement", "skipped": None, "steps": [{
                "id": "check/1", "name": "make test", "kind": "command", "layer": "project", "part": "replace", "runs": "process",
                "when": {"paths": [], "labels": [], "flow": None}, "minutes": 20,
                "digest": check["steps"][0]["digest"], "run": "make test", "read": None, "agent": None, "skill": None,
                "folder": None, "skills": [], "env": []}]})
        frozen = bundle["files"]
        self.assertEqual(frozen["steps/mine/x.sh"], {"text": "", "executable": True})
        self.assertEqual(frozen["steps/mine/b"], {"base64": "/w==", "executable": False})
        self.assertEqual(json.loads(frozen[".claude-plugin/plugin.json"]["text"])["name"], "task-flow")
        self.assertEqual(json.loads(frozen["flow.json"]["text"]), {"format": 1, "actions": bundle["actions"]})
        self.assertNotIn("defaults/review/step.toml", frozen)

    def test_the_same_files_give_the_same_bytes(self):
        files = {FLOW: REVIEW, **step("mine", RUBRIC), **SKILL}
        self.assertEqual(combined(self, files).text(), combined(self, files).text())


if __name__ == "__main__":
    unittest.main()
