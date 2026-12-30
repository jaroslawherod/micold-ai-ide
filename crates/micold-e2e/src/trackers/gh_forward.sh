# Starts gh_forward.py, unless it runs already. Both are in $HOME, which a new pod of the same
# daemon still has; the socket and the process are not (#3280).
pgrep -f '^python3 .*/gh_forward\.py' >/dev/null || {
    rm -f /tmp/gh.sock
    setsid python3 "$HOME/gh_forward.py" /tmp/gh.sock fake-github 8080 >/tmp/gh_forward.log 2>&1 </dev/null &
}
for _ in 1 2 3 4 5 6 7 8 9 10; do [ -S /tmp/gh.sock ] && break; sleep 1; done
[ -S /tmp/gh.sock ]
