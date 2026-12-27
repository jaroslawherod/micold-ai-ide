#!/usr/bin/env bash
# Preflight for speckit-autopilot: can this environment complete the flow? Run it before any fetch
# or claim, so a missing piece leaves no label, comment or claim on the issue.
#
# Usage: preflight.sh        (PREFLIGHT_NEED_LSP=1 also requires rust-analyzer)
#
# Checks everything and names every problem at once. Prints PREFLIGHT-OK (exit 0), or
# PREFLIGHT-FAILED "this environment cannot run the flow, because:" and one line per problem
# (exit 1). The merge step uses `gh pr merge`, so `gh` is the merge route.
set -uo pipefail

# A session shell often lacks the user-level tool dirs (#2282). Append them, after PATH so a tool
# already on PATH wins, and name them when a tool is still missing.
extra_dirs=("$HOME/.cargo/bin" "${MISE_DATA_DIR:-$HOME/.local/share/mise}/shims" "$HOME/.local/bin")
added=()
for d in "${extra_dirs[@]}"; do
  case ":$PATH:" in *":$d:"*) ;; *) [ -d "$d" ] && { PATH="$PATH:$d"; added+=("$d"); } ;; esac
done
off_path=""

problems=()
add() { problems+=("$1"); }

# The required tools are the `session` rows of scripts/checks/image-binaries.list (#2247); a missing one is
# one line naming what needs it and how to get it. Every `session` tool needs an entry in hint().
here="${BASH_SOURCE[0]}"; case "$here" in */*) here="${here%/*}" ;; *) here=. ;; esac
list="$here/../checks/image-binaries.list"

hint() { # <tool>: sets $reason to "needed by ...; install: ..."
  case "$1" in
    git) reason="needed by every autopilot script; install: apt-get install git" ;;
    gh) reason="needed by the merge step (gh pr merge) and the PR scripts; install: apt-get install gh (https://cli.github.com)" ;;
    jq) reason="needed by scripts/autopilot/supervisor.sh to read PR state; install: apt-get install jq" ;;
    python3) reason="needed by scripts/autopilot/run-status.sh and the autopilot's helper scripts; install: apt-get install python3" ;;
    mise) reason="runs the repository's mise run tasks and installs the Rust toolchain; install: curl https://mise.run | sh" ;;
    uptime) reason="needed by scripts/local-stack/local-stack-session-probe.sh to check the session image; install: apt-get install procps" ;;
    cargo) reason="the Rust toolchain; mise installs it on the first mise run (install: mise install)" ;;
    rust-analyzer) reason="needed for LSP navigation (PREFLIGHT_NEED_LSP=1); install: rustup component add rust-analyzer" ;;
    *) reason="needed by the autopilot scripts; install: with your package manager" ;;
  esac
}

required=()
mise_row=0
if [ ! -r "$list" ]; then
  add "cannot read the session tool list $list"
else
  while IFS= read -r line || [ -n "$line" ]; do
    line="${line%%#*}"
    read -r binary image tag extra <<<"$line"
    { [ "$tag" = session ] && [ -z "$extra" ] && { [ "$image" = daemon ] || [ "$image" = host ]; }; } || continue
    [ "$binary" = mise ] && mise_row=1
    required+=("$binary")
  done <"$list"
fi
[ "${PREFLIGHT_NEED_LSP:-}" = 1 ] && required+=(rust-analyzer)
for t in ${required[@]+"${required[@]}"}; do
  # mise installs cargo: its absence is no problem of its own, whether or not mise is present.
  [ "$t" = cargo ] && [ "$mise_row" = 1 ] && continue
  if loc="$(command -v "$t" 2>/dev/null)"; then
    for d in ${added[@]+"${added[@]}"}; do [ "${loc%/*}" = "$d" ] && off_path="$off_path:$d"; done
    continue
  fi
  hint "$t"
  add "missing tool $t: $reason (looked on PATH and in ${extra_dirs[*]})"
done

have() { command -v "$1" >/dev/null 2>&1; }

if have mise; then
  # `mise trust --show` also lists ancestor configs: judge only this repo's own line.
  root="$(git rev-parse --show-toplevel 2>/dev/null)"; [ -n "$root" ] || root="$PWD"
  shown="${root/#$HOME/\~}"
  while IFS= read -r line; do
    case "$line" in
      "$root: "* | "$shown: "*)
        case "$line" in *untrusted*) add "mise config is untrusted: run 'mise trust'" ;; esac ;;
    esac
  done < <(mise trust --show 2>&1)
fi

if have git; then
  if out="$(git ls-remote origin HEAD 2>&1 >/dev/null)"; then :; else
    msg="git ls-remote origin HEAD failed: $out"
    url="$(git remote get-url origin 2>/dev/null || true)"
    case "$out" in
      *"Host key verification failed"*)
        case "$url" in
          git@* | ssh://*) msg="$msg (remote is $url: the HTTPS rewrite or credential helper is missing, not SSH)" ;;
        esac ;;
    esac
    add "$msg"
  fi
  # user.useConfigOnly needs both; the daemon names where the identity comes from (#2248).
  hint=""
  [ -z "${MICOLD_GIT_IDENTITY_MISSING:-}" ] || hint=": ${MICOLD_GIT_IDENTITY_MISSING}"
  # The daemon may deliver the author as GIT_AUTHOR_*/GIT_COMMITTER_* env vars with no git config (#2342).
  [ -n "$(git config user.name 2>/dev/null)" ] || { [ -n "${GIT_AUTHOR_NAME:-}" ] && [ -n "${GIT_COMMITTER_NAME:-}" ]; } || add "git config user.name is not set${hint}"
  [ -n "$(git config user.email 2>/dev/null)" ] || { [ -n "${GIT_AUTHOR_EMAIL:-}" ] && [ -n "${GIT_COMMITTER_EMAIL:-}" ]; } || add "git config user.email is not set${hint}"
fi

if have gh; then
  gh auth status >/dev/null 2>&1 || add "gh is not authenticated (gh auth status fails): no merge route"
fi

if [ ${#problems[@]} -eq 0 ]; then
  echo "PREFLIGHT-OK"
  # This script is a subprocess: its PATH is gone on exit. Tell the caller what the later steps need.
  [ -z "$off_path" ] || echo "PREFLIGHT-PATH tools found off PATH; prefix each later command with: export PATH=\"\$PATH$off_path\";"
  exit 0
fi
echo "PREFLIGHT-FAILED this environment cannot run the flow, because:"
for p in "${problems[@]}"; do echo "  - $p"; done
exit 1
