"""`micold-flow rerun`: a failed check is run again as often as its class allows, and each repeat stands on the pull
request (contracts/helpers.md)."""

import re
import time
import urllib.parse
from pathlib import Path

from . import github

# How often a check is run again for one commit.
REPEATS = {"ci": 2, "flaky": 1}
WORDS = {"ci": "CI trouble", "flaky": "a known flaky test"}
USED_UP = {"ci": "ask your coordinator", "flaky": "treat it as code"}
GO_ON = "<!-- micold-rerun:go-on -->"
# Who belongs to the repository: the comment of anyone else counts nothing.
MEMBERS = ("OWNER", "MEMBER", "COLLABORATOR")
FAILED = ("failure", "timed_out", "cancelled", "startup_failure")
# Seconds to wait for GitHub to list the repeat, and between two looks.
WAIT, INTERVAL = 120, 5


class Not(Exception):
    """The check is not run again, and why."""


def rerun(root, repo, pr, check, kind, evidence, issue=None, go_on=False):
    """Ask GitHub to run the failed check of the pull request again: what to say of it."""
    base = f"repos/{repo}"
    head = github.api("GET", f"{base}/pulls/{pr}")["head"]["sha"]
    run = _latest(base, head, check)
    if run is None:
        raise Not(f'the head {head} has no check "{check}"')
    if run["status"] != "completed" or run["conclusion"] not in FAILED:
        raise Not(f'"{check}" did not fail: it is {run["conclusion"] or run["status"]}. Report the pull request again')
    if run["app"]["slug"] != "github-actions":
        raise Not(f'"{check}" is no job of GitHub Actions and cannot be run again: ask your coordinator')
    evidence = " ".join(evidence.split())
    if kind == "flaky":
        _known(root, base, issue, evidence)

    comments = f"{base}/issues/{pr}/comments"
    mark = f"<!-- micold-rerun:{check}:{head}:{kind} -->"
    own = _own()
    said = [comment["body"] for comment in github.pages(comments) if _counts(comment, own)]
    since = max((at + 1 for at, body in enumerate(said) if body.startswith(GO_ON)), default=0)
    if kind == "ci":
        said = said[since:]
    repeats = sum(body.startswith(mark) for body in said)
    if go_on and kind == "ci" and repeats:
        github.api("POST", comments, {"body": f"{GO_ON}\nThe owner let the task go on: the repeats for CI trouble start anew."})
        repeats = 0
    if repeats >= REPEATS[kind]:
        raise Not(f"the repeats are used up: {USED_UP[kind]}")

    which = f"{repeats + 1} of {REPEATS[kind]}"
    named = f" Known by #{issue}." if issue else ""
    body = (f"{mark}\n`{check}` failed at {head} and is run again, repeat {which}: {WORDS[kind]}.{named}\n\n"
            f"Evidence: {evidence}")
    # The comment comes first, so that a repeat that was cut off counts.
    comment = github.api("POST", comments, {"body": body})
    try:
        github.api("POST", f"{base}/actions/jobs/{run['id']}/rerun")
    except github.Refused as error:
        github.api("DELETE", f"{base}/issues/comments/{comment['id']}")
        raise Not(f'GitHub refused to run "{check}" again ({error}): nothing was counted, ask your coordinator') from error

    lines = [f'"{check}" is run again, repeat {which}.']
    if not _listed(base, head, check, run["id"]):
        lines.append("Its new run is not listed yet: the report may be refused once. Report again, and ask for no other repeat.")
    lines.append("Now report the pull request again and end your turn. Do not wait for the result.")
    return "\n".join(lines)


def _own():
    """The login of the token's user; None for an app's token, which has none."""
    try:
        return github.api("GET", "user")["login"]
    except github.Refused:
        return None


def _counts(comment, own):
    """Whether a marker in this comment counts: it is the token's own, or of someone who belongs to the repository.
    What an app's token wrote is told only by its author being an app."""
    if comment.get("author_association") in MEMBERS:
        return True
    user = comment.get("user") or {}
    return user.get("login") == own if own else user.get("type") == "Bot"


def _latest(base, head, check):
    """The newest run of the check for the commit."""
    name = urllib.parse.quote(check, safe="")
    found = github.api("GET", f"{base}/commits/{head}/check-runs?check_name={name}&per_page=100")
    return max(found["check_runs"], key=lambda run: run["id"], default=None)


def _listed(base, head, check, old):
    until = time.monotonic() + WAIT
    while True:
        try:
            if _latest(base, head, check)["id"] > old:
                return True
        except github.Silent:
            # The repeat is asked for: a look that fails is not a repeat that fails.
            pass
        if time.monotonic() >= until:
            return False
        time.sleep(INTERVAL)


def _known(root, base, issue, evidence):
    """A known flaky test is named by an open issue, or by a line of the project's record."""
    if issue is None:
        if not _names_a_line(root, evidence):
            raise Not("a known flaky test is named by an open issue (--issue) or by a line of the project's record in the "
                      "evidence, written <file>:<line>; what nothing names is code")
        return
    try:
        found = github.api("GET", f"{base}/issues/{issue}")
    except github.Refused as error:
        raise Not(f"#{issue} cannot be read: {error}") from error
    if found["state"] != "open" or "pull_request" in found:
        raise Not(f"#{issue} is no open issue")


def _names_a_line(root, evidence):
    """Whether the evidence names a line that a file of the checkout has, as `<file>:<line>`."""
    top = Path(root).resolve()
    for name, line in re.findall(r"([\w./-]+):(\d+)", evidence):
        file = (top / name).resolve()
        if file.is_relative_to(top) and file.is_file():
            if 0 < int(line) <= len(file.read_bytes().splitlines()):
                return True
    return False
