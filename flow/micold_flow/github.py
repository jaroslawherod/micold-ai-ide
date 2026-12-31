"""GitHub through `gh api` and nothing else of `gh`, for the helpers (contracts/helpers.md)."""

import json
import re
import subprocess

from .worktrees import GitFailed, Worktree

# What GitHub says when it is not the call that is wrong: nothing is known, call it again.
_LATER = 429
_LIMITED = "rate limit"
# Whose words count beside the token's own: who belongs to the repository.
MEMBERS = ("OWNER", "MEMBER", "COLLABORATOR")


class Silent(Exception):
    """GitHub did not answer: nothing is known."""


class Refused(Exception):
    """GitHub answered and refused the call."""

    def __init__(self, status, message):
        super().__init__(message)
        self.status = status


def repository_of(url):
    """`<owner>/<name>` of the URL of a remote; None for a folder."""
    found = re.fullmatch(r"(?:(?:https?|ssh|git)://[^/]+/|[\w.-]+@[\w.-]+:)([\w.-]+)/([\w.-]+?)(?:\.git)?/?", url)
    return "/".join(found.groups()) if found else None


def origin(root):
    """The repository of the checkout's `origin`; None when it has none on a server."""
    try:
        return repository_of(Worktree("the checkout", str(root), None).origin())
    except GitFailed:
        return None


def _gh(arguments, given):
    try:
        ran = subprocess.run(["gh", *arguments], input=given, capture_output=True, encoding="utf-8", errors="replace",
                             timeout=60)
    except (OSError, subprocess.TimeoutExpired) as error:
        raise Silent(f"gh could not be run: {error}") from error
    return ran.returncode, ran.stdout, ran.stderr


def api(method, path, body=None):
    """What `gh api` answers for a call, as a value; None for an empty answer."""
    arguments = ["api", "-X", method, path]
    given = None
    if body is not None:
        arguments += ["--input", "-"]
        given = json.dumps(body)
    code, out, errors = _gh(arguments, given)
    if code == 0:
        try:
            return json.loads(out) if out.strip() else None
        except ValueError as error:
            raise Silent(f"gh api {path} answered no JSON") from error
    found = re.search(r"\(HTTP (\d+)\)", errors)
    status = int(found.group(1)) if found else 0
    said = errors.strip().removeprefix("gh: ") or f"gh ended with {code}"
    if not 400 <= status < 500 or status == _LATER or _LIMITED in said.lower():
        raise Silent(f"GitHub did not answer {method} {path}: {said}")
    raise Refused(status, said)


def pages(path, size=100):
    """Every row of a list that GitHub gives in pages."""
    rows, page, joined = [], 1, "&" if "?" in path else "?"
    while True:
        found = api("GET", f"{path}{joined}per_page={size}&page={page}")
        rows += found
        if len(found) < size:
            return rows
        page += 1


def own():
    """The login of the token's user; None for an app's token, which has none."""
    try:
        return api("GET", "user")["login"]
    except Refused:
        return None


def trusted(row, login):
    """Whether a marker in this comment or issue counts: it is the token's own (`login`, from `own`), or of someone who
    belongs to the repository. What an app's token wrote is told only by its author being an app."""
    if row.get("author_association") in MEMBERS:
        return True
    user = row.get("user") or {}
    return user.get("login") == login if login else user.get("type") == "Bot"
