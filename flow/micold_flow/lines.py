"""The line of a key in a TOML file, which `tomllib` does not give."""

import bisect
import re
import sys
import tomllib

_BARE = re.compile(r"[A-Za-z0-9_-]+")
_POSITION = re.compile(r" \(at (?:line (\d+), column \d+|end of document)\)$")


def syntax_error(text):
    """Line and message when `text` is not TOML, else None."""
    try:
        tomllib.loads(text)
    except tomllib.TOMLDecodeError as error:
        found = _POSITION.search(str(error))
        end = text.rstrip("\n").count("\n") + 1
        line = int(found[1]) if found and found[1] else end
        return line, _POSITION.sub("", str(error))
    except ValueError:
        # Python's own limit, which has no position: the first line whose text up to there fails in the same way.
        lines = text.split("\n")
        first = bisect.bisect_left(range(1, len(lines) + 1), True, key=lambda count: _number_too_long("\n".join(lines[:count])))
        return first + 1, number_too_long()
    return None


def number_too_long():
    return f"a number has more than {sys.get_int_max_str_digits()} digits"


def _number_too_long(text):
    try:
        tomllib.loads(text)
    except tomllib.TOMLDecodeError:
        return False
    except ValueError:
        return True
    return False


class Lines:
    """From table and key to line, for a text that `tomllib` reads. A key inside a value (an inline table, a list) has
    the line of the statement that holds it."""

    def __init__(self, text):
        self._text = text
        self._index = {}
        table = ()
        at = self._space(0, newlines=True)
        while at < len(text):
            line = text.count("\n", 0, at) + 1
            if text[at] == "[":
                table, at = self._key(at + (2 if text.startswith("[[", at) else 1))
                self._note(table, line)
                at = text.index("]", at)
            else:
                key, at = self._key(at)
                self._note(table + key, line)
            at = self._space(self._end_of_statement(at), newlines=True)

    def of(self, *path):
        """The line of the key, or of the nearest one that would hold it."""
        while path and path not in self._index:
            path = path[:-1]
        return self._index.get(path, 1)

    def _note(self, path, line):
        for length in range(1, len(path) + 1):
            self._index.setdefault(path[:length], line)

    def _space(self, at, newlines=False):
        text = self._text
        while at < len(text):
            if text[at] == "#" and newlines:
                at = self._line_end(at)
            elif text[at] in (" \t\r\n" if newlines else " \t"):
                at += 1
            else:
                break
        return at

    def _line_end(self, at):
        end = self._text.find("\n", at)
        return len(self._text) if end < 0 else end

    def _key(self, at):
        """A dotted key that starts at `at`, and where it ends."""
        parts = []
        while True:
            at = self._space(at)
            if self._text[at] in "\"'":
                end = self._string(at)
                parts.append(tomllib.loads("k = " + self._text[at:end])["k"])
            else:
                end = _BARE.match(self._text, at).end()
                parts.append(self._text[at:end])
            at = self._space(end)
            if self._text[at] != ".":
                return tuple(parts), at
            at += 1

    def _string(self, at):
        """Where the string that starts at `at` ends."""
        text, quote = self._text, self._text[at]
        close = quote * 3 if text.startswith(quote * 3, at) else quote
        at += len(close)
        while not text.startswith(close, at):
            at += 2 if quote == '"' and text[at] == "\\" else 1
        at += len(close)
        # A text of several lines may end with one or two quotes of its own.
        while len(close) == 3 and text.startswith(quote, at):
            at += 1
        return at

    def _end_of_statement(self, at):
        text, depth = self._text, 0
        while at < len(text) and (depth or text[at] != "\n"):
            if text[at] in "\"'":
                at = self._string(at)
            elif text[at] == "#":
                at = self._line_end(at)
            else:
                depth += {"[": 1, "{": 1, "]": -1, "}": -1}.get(text[at], 0)
                depth = max(depth, 0)
                at += 1
        return at
