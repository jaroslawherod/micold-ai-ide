#!/usr/bin/env bash
# Doc check for the coordinator's resume command (#2632, FR-001 and the commands FR-002 to FR-016 rely on):
# SKILL.md has the `resume` argument hint and links resume.md, and every `bot-ledger.sh` command
# named in resume.md exists in bot_ledger.py CMDS. SKILL_DIR overrides the skill directory.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
SKILL_DIR="${SKILL_DIR:-$ROOT/.claude/skills/coordinator}"
PY="$ROOT/scripts/autopilot/bot_ledger.py"
fail=0
ok() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: want [$3] got [$2]"; fail=1; fi; }

ok "SKILL.md argument-hint has resume [<bot-name>]" "$(grep -c '^argument-hint:.*resume \[<bot-name>\]' "$SKILL_DIR/SKILL.md")" "1"
ok "SKILL.md links resume.md" "$(grep -c '\](resume\.md)' "$SKILL_DIR/SKILL.md" | grep -c '^[1-9]')" "1"
ok "resume.md exists" "$([ -f "$SKILL_DIR/resume.md" ] && echo yes)" "yes"

cmds="$(python3 -B -c '
import sys; sys.path.insert(0, sys.argv[1]); import bot_ledger
print(" ".join(sorted(bot_ledger.CMDS)))' "$ROOT/scripts/autopilot")"
ok "bot_ledger.py CMDS lists the seven commands" "$cmds" "event note owner restarts row select tick"
named="$(grep -oE 'bot-ledger\.sh `?[a-z]+' "$SKILL_DIR/resume.md" | sed -E 's/.*[ `]//' | sort -u)"
ok "resume.md names at least one bot-ledger.sh command" "$([ -n "$named" ] && echo yes)" "yes"
missing=""
for c in $named; do case " $cmds " in *" $c "*) ;; *) missing="$missing $c" ;; esac; done
ok "every bot-ledger.sh command named in resume.md exists in CMDS" "${missing# }" ""
exit $fail
