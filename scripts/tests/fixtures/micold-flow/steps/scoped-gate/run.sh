# The scoped gate as a step of a flow: 0 passed, 1 the change does not pass, 2 it could not run. A step stops its flow
# on anything else than 0 and 1, so the script is not called bare.
git merge-base origin/main HEAD >/dev/null 2>&1 || { echo "no merge base with origin/main: fetch it"; exit 2; }
scripts/autopilot/scoped-gate.sh
code=$?
[ "$code" -eq 0 ] && exit 0
# 126, 127 and 128 or more: a tool is missing, or a signal ended it.
[ "$code" -ge 126 ] && exit 2
exit 1
