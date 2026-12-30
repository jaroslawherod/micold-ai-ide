# Starts gh_forward.py, unless it runs already. Both are in $HOME, which a new pod of the same
# daemon still has; the socket and the process are not (#3280).
# The arguments are for scripts/tests/gh-forward.test.sh: <socket> <host> <port>.
sock=${1:-/tmp/gh.sock}
pgrep -f "^python3 .*/gh_forward\.py $sock " >/dev/null || {
    rm -f "$sock"
    setsid python3 "$HOME/gh_forward.py" "$sock" "${2:-fake-github}" "${3:-8080}" >"$sock.log" 2>&1 </dev/null &
}
for _ in 1 2 3 4 5 6 7 8 9 10; do [ -S "$sock" ] && break; sleep 1; done
[ -S "$sock" ]
