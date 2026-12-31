#!/usr/bin/env python3
"""A stand-in for `gh` in the orchestrator's suite (#3062 T002): `gh api` goes to the fake GitHub
that `MICOLD_FAKE_GITHUB` names, every other call is refused. It takes what `micold-flow` and the
steps' texts give `gh api`: a method, fields, a JSON body from a file or from standard input. As
`gh` does, it prints the body of an answer, and for an error says `gh: <message> (HTTP <status>)`
and ends with 1."""

import json
import os
import sys
import urllib.error
import urllib.request


def refused(what):
    print(f"gh: the stand-in of the suite takes `gh api` alone, not {what}", file=sys.stderr)
    sys.exit(1)


def arguments():
    given = sys.argv[1:]
    if given[:1] != ["api"]:
        refused(" ".join(given[:2]) or "nothing")
    method, path, fields, body = None, None, {}, None
    rest = iter(given[1:])
    for one in rest:
        if one in ("-X", "--method"):
            method = next(rest)
        elif one in ("-f", "--raw-field", "-F", "--field"):
            name, _, value = next(rest).partition("=")
            if one in ("-F", "--field") and value in ("true", "false", "null"):
                value = json.loads(value)
            elif one in ("-F", "--field") and value.lstrip("-").isdigit():
                value = int(value)
            if name.endswith("[]"):
                fields.setdefault(name[:-2], []).append(value)
            else:
                fields[name] = value
        elif one in ("-H", "--header"):
            next(rest)
        elif one == "--input":
            name = next(rest)
            if name == "-":
                body = sys.stdin.buffer.read()
            else:
                with open(name, "rb") as file:
                    body = file.read()
        elif one.startswith("-") or path is not None:
            refused(one)
        else:
            path = one
    if path is None:
        refused("a call without a path")
    if fields:
        body = json.dumps(fields).encode("utf-8")
    return method or ("POST" if body is not None else "GET"), path, body


def main():
    method, path, body = arguments()
    base = os.environ.get("MICOLD_FAKE_GITHUB")
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    if not base or not token:
        refused("a call without MICOLD_FAKE_GITHUB and a token")
    request = urllib.request.Request(f"{base}/{path.lstrip('/')}", data=body, method=method)
    request.add_header("Authorization", f"token {token}")
    if body is not None:
        request.add_header("Content-Type", "application/json")
    # The fake is on this machine: no proxy of the environment stands between.
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    try:
        with opener.open(request, timeout=30) as answer:
            sys.stdout.buffer.write(answer.read())
    except urllib.error.HTTPError as error:
        text = error.read()
        sys.stdout.buffer.write(text)
        try:
            message = json.loads(text)["message"]
        except (ValueError, KeyError, TypeError):
            message = error.reason
        print(f"gh: {message} (HTTP {error.code})", file=sys.stderr)
        sys.exit(1)
    except OSError as error:
        print(f"gh: {error}", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
