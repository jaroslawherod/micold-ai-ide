#!/usr/bin/env bash
# The kind tests' gh forwarder (#3280): a new pod keeps $HOME and loses the socket and the process,
# and the starter in $HOME brings both back.
set -euo pipefail

src="$(cd "$(dirname "$0")/../.." && pwd)/crates/micold-e2e/src/trackers"
work="$(mktemp -d)"
export HOME="$work/home"
mkdir "$HOME" "$work/www"
cp "$src/gh_forward.py" "$src/gh_forward.sh" "$HOME/"
echo answered >"$work/www/it"
sock="$work/gh.sock"

forwarder() { pgrep -f "^python3 .*/gh_forward\.py $sock " || true; }
server=
cleanup() {
    for pid in $(forwarder) $server; do kill "$pid" 2>/dev/null || true; done
    rm -rf "$work"
}
trap cleanup EXIT
fail() { echo "FAIL: $*" >&2; exit 1; }

port="$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')"
python3 -m http.server "$port" --bind 127.0.0.1 --directory "$work/www" >/dev/null 2>&1 &
server=$!
for _ in $(seq 50); do curl -sf --noproxy '*' "http://127.0.0.1:$port/it" >/dev/null && break; sleep 0.1; done

start() { sh "$HOME/gh_forward.sh" "$sock" 127.0.0.1 "$port"; }
asked() { curl -sf --max-time 5 --unix-socket "$sock" http://fake/it; }

start || fail "the forwarder did not start"
[ "$(asked)" = answered ] || fail "no answer through the socket"

first="$(forwarder)"
start || fail "a second start failed"
[ "$(forwarder)" = "$first" ] || fail "a second start replaced the forwarder"

# A new pod of the same daemon.
kill "$first"
for _ in $(seq 50); do [ -z "$(forwarder)" ] && break; sleep 0.1; done
rm "$sock"
if asked >/dev/null; then fail "an answer without a forwarder"; fi

start || fail "the forwarder did not start again"
[ "$(asked)" = answered ] || fail "no answer in the new pod"

echo "ok gh-forward"
