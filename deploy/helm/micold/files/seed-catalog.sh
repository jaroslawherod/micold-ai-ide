#!/bin/sh
# Seed one daemon's directory (#1732, FR-017, FR-021): a daemon.toml and an empty catalog. With
# SEED_DEMO=1 (tests only, BUG-2093) also a git project `demo` with a worktree `feature`, and a
# projects.json that serves it with two structured sessions, one in the project root and one in the
# worktree. No AI CLI is involved. POSIX sh and git only, so both
# scripts/local-stack.sh (process mode) and the chart's seed init container (kind mode) run it.
#
#   seed-catalog.sh <dir>
#   SEED_DEMO                 1 seeds the demo project and its sessions (unset: an empty catalog)
#   SEED_NAME                 the daemon's name and id (local)
#   SEED_KIND                 [daemon] kind (host)
#   SEED_LISTEN               [listen] socket: "auto", a path, or "none" for no [listen] (auto);
#                             a kubernetes daemon has no socket to serve, its link dials out
#   SEED_START_GATE_MODE      [session.start_gate] mode, `warn` or `block` (#2449; unset: the daemon's default)
#   SEED_START_GATE_PER_UNIT_MIB [session.start_gate] per_unit_mib (#2778 M5, tests: above the host's memory caps it at 1 worker)
#   SEED_START_GATE_MAX_LOAD  [session.start_gate] max_load, a number (#2778, tests: the kind runner's load is the whole host's)
#   SEED_ORCHESTRATOR_SOCKET  [orchestrator_link] socket; unset derives it from the daemon's endpoint
#   SEED_ORCHESTRATOR_URL     the orchestrator's https link URL (#2456): writes [orchestrator] with the
#                             files `micold-daemon enroll` leaves in $dir/enrollment, not [orchestrator_link]

set -eu

dir="$1"
name="${SEED_NAME:-local}"
repo="$dir/seed/demo"
g() { git -C "$repo" -c user.name=micold-local -c user.email=local@micold.invalid "$@"; }

# $dir/home is the daemon sidecar's HOME (#2190): sessions' `~/.claude` persists on the data volume.
mkdir -p "$dir/daemon" "$dir/orchestrator" "$dir/run" "$dir/repos" "$dir/home"
chmod 700 "$dir/run"
# The demo project is for tests only (BUG-2093): with SEED_DEMO=1 it is created and listed; without,
# the catalog starts empty. projects.json is the user's catalog once it exists (#2071): the seed
# writes it only when absent and never reads, edits or deletes one.
demo=""
if [ "${SEED_DEMO:-}" = 1 ]; then
  demo=1
  mkdir -p "$repo"
  if [ ! -d "$repo/.git" ]; then
    g init -q -b main
    echo "# demo" >"$repo/README.md"
    g add README.md
    g commit -q -m "demo"
    g worktree add -q -b feature "$repo/.claude/worktrees/feature"
  fi
  [ -e "$dir/daemon/projects.json" ] || cat >"$dir/daemon/projects.json" <<JSON
{"schema_version":1,"projects":[{"path":"$repo","display_name":"demo","is_git_repo":true,"sessions":[
{"id":"6f1c2a54-0000-4000-8000-000000000001","title":"Fix the login bug","kind":"Structured"},
{"id":"6f1c2a54-0000-4000-8000-000000000002","worktree_dir":"feature","title":"Add dark mode","kind":"Structured"}]}]}
JSON
  # Each demo session's Claude Code transcript (#2216), under the HOME the daemon sidecar has: a
  # session with no recorded conversation is removed when the daemon starts again (#1852) once Claude
  # Code has recorded any other, so without these a daemon restart drops the demo. One user line.
  transcript() {
    t="$dir/home/.claude/projects/$(printf '%s' "$2" | tr -c 'A-Za-z0-9' '-')"
    mkdir -p "$t"
    [ -e "$t/$1.jsonl" ] || printf '{"type":"user","cwd":"%s","sessionId":"%s","message":{"role":"user","content":"%s"}}\n' \
      "$2" "$1" "$3" >"$t/$1.jsonl"
  }
  transcript 6f1c2a54-0000-4000-8000-000000000001 "$repo" "Fix the login bug"
  transcript 6f1c2a54-0000-4000-8000-000000000002 "$repo/.claude/worktrees/feature" "Add dark mode"
fi
link_socket=""
listen="[listen]
socket = \"${SEED_LISTEN:-auto}\""
[ "${SEED_LISTEN:-auto}" != none ] || listen=""
[ -z "${SEED_ORCHESTRATOR_SOCKET:-}" ] || link_socket="socket = \"$SEED_ORCHESTRATOR_SOCKET\""
link="[orchestrator_link]
enabled = true
$link_socket"
if [ -n "${SEED_ORCHESTRATOR_URL:-}" ]; then
  link="[orchestrator]
url = \"$SEED_ORCHESTRATOR_URL\"
ca_file = \"$dir/enrollment/ca.crt\"
cert_file = \"$dir/enrollment/daemon.crt\"
key_file = \"$dir/enrollment/daemon.key\""
fi
cat >"$dir/daemon.toml" <<TOML
schema = 1

[daemon]
name = "$name"
id = "$name"
kind = "${SEED_KIND:-host}"
data_dir = "$dir/daemon"

# Where adding a project by GitHub URL clones it (needs git in the daemon's image).
[storage]
clone_root = "$dir/repos"

$listen

$link

TOML
[ -z "${SEED_START_GATE_MODE:-}${SEED_START_GATE_PER_UNIT_MIB:-}${SEED_START_GATE_MAX_LOAD:-}" ] || printf '\n[session.start_gate]\n' >>"$dir/daemon.toml"
[ -z "${SEED_START_GATE_MODE:-}" ] || printf 'mode = "%s"\n' "$SEED_START_GATE_MODE" >>"$dir/daemon.toml"
[ -z "${SEED_START_GATE_PER_UNIT_MIB:-}" ] || printf 'per_unit_mib = %s\n' "$SEED_START_GATE_PER_UNIT_MIB" >>"$dir/daemon.toml"
[ -z "${SEED_START_GATE_MAX_LOAD:-}" ] || printf 'max_load = %s\n' "$SEED_START_GATE_MAX_LOAD" >>"$dir/daemon.toml"
[ -z "$demo" ] || printf '\n[[projects]]\npath = "%s"\n' "$repo" >>"$dir/daemon.toml"
