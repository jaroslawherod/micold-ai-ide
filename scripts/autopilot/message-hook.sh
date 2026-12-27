#!/usr/bin/env bash
# PreToolUse hook on send_parent_input and send_session_input (#2727): no message leaves a bot or
# unit without schema validation.
#
# A body whose first line is `msg: <KIND>` is validated with schema.sh against that kind's schema
# (`schema.sh receive -`); an invalid one is blocked with exit 2 and the failing field on stderr.
# Any other input (a slash command such as /clear or /speckit-autopilot resume, a plain prompt)
# passes unchecked.
set -uo pipefail
text=$(jq -r '.tool_input.text // empty' 2>/dev/null) || exit 0
case $text in "msg: "*) ;; *) exit 0 ;; esac
body=${text//$'\r'/}
err=$(printf '%s\n' "$body" | "$(dirname "$0")/schema.sh" receive - 2>&1 >/dev/null) && exit 0
echo 'message blocked: it does not match its msg kind; fix the field(s) below and send again.' >&2
printf '%s\n' "$err" >&2
exit 2
