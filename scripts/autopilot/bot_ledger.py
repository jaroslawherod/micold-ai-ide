#!/usr/bin/env python3
"""The coordinator's bot ledger (#2632). See bot-ledger.sh for the commands.

Also the shared ledger access of queue.py: `ledger_path`, `locked_update` and `write`.
"""
import fcntl
import os
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import schema  # noqa: E402


class Refused(Exception):
    pass


def ledger_dir():
    return os.environ.get("ORCHESTRATOR_DIR", ".orchestrator")


def ledger_path(bot):
    if bot.endswith(".yml") or "/" in bot:
        return bot
    return os.path.join(ledger_dir(), bot + ".yml")


def write(path, doc):
    errs = schema.validate("bot-ledger", doc)
    if errs:
        raise Refused("would invalidate the ledger: " + "; ".join(errs))
    fd, tmp = tempfile.mkstemp(dir=os.path.dirname(os.path.abspath(path)), prefix=".queue-", suffix=".tmp")
    try:
        with os.fdopen(fd, "w") as f:
            f.write("\n".join(schema.dump(doc)) + "\n")
        os.chmod(tmp, os.stat(path).st_mode & 0o7777)
        os.replace(tmp, path)
    except BaseException:
        if os.path.exists(tmp):
            os.unlink(tmp)
        raise


def locked_update(path, fn):
    """Lock `<path>.lock`, parse and validate the ledger, run `fn(doc)` -> (out, changed), and
    write it back atomically when changed (refused when the result would not validate)."""
    if not os.path.isfile(path):
        raise Refused("no ledger at %s" % path)
    with open(path + ".lock", "w") as lk:
        fcntl.flock(lk, fcntl.LOCK_EX)
        try:
            doc = schema.parse(open(path).read())
        except schema.YamlError as e:
            raise Refused("the ledger is not readable: %s" % e)
        errs = schema.validate("bot-ledger", doc)
        if errs:
            raise Refused("the ledger is invalid: " + "; ".join(errs))
        doc.setdefault("units", [])
        out, changed = fn(doc)
        if changed:
            write(path, doc)
    return out
