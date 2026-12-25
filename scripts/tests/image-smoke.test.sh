#!/usr/bin/env bash
# Drives scripts/checks/image-smoke.sh (#2126 T022, FR-020, SC-009) with a stub container runtime: the
# stub's image holds only the executables in STUB_HAS. Removing `gh` from the daemon image must
# fail the smoke test naming `gh`. No container runtime needed.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/checks/image-smoke.sh"

failures=0
cases=0
ok() { cases=$((cases + 1)); printf 'ok    %s\n' "$1"; }
fail() { cases=$((cases + 1)); failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }
check() { if eval "$2"; then ok "$1"; else fail "$1 (exit $rc; out: $out)"; fi; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin"
# `docker run --rm --entrypoint <bin> <image> --version` succeeds when <bin> is in STUB_HAS.
cat >"$work/bin/docker" <<'STUB'
#!/usr/bin/env bash
case "$1" in
  --version) echo "Docker version 27" ;;
  run)
    # The model probe (#2981): `sh -c '<claude … | jq …>'`, run here for real against a stand-in claude.
    case " $* " in *" --entrypoint sh "*)
      case " $* " in *" --network none "*) ;; *) echo "probe was not offline" >&2; exit 1 ;; esac
      while [ "$1" != -c ]; do shift; done
      PATH="$(dirname "$0")/image:$PATH" exec sh "$@" ;;
    esac
    while [ "$#" -gt 0 ]; do
      [ "$1" = --entrypoint ] && { bin="$2"; break; }
      shift
    done
    case " ${STUB_HAS:-} " in *" $bin "*) exit 0 ;; *) echo "exec: \"$bin\": executable file not found" >&2; exit 127 ;; esac ;;
esac
STUB
chmod +x "$work/bin/docker"
mkdir "$work/bin/image"
cat >"$work/bin/image/claude" <<'STUB'
#!/usr/bin/env bash
grep -q '"subtype":"initialize"' || { echo "no initialize request" >&2; exit 1; }
[ -z "${STUB_SILENT:-}" ] || exit 0
printf '{"type":"control_response","response":{"subtype":"success","request_id":"a","response":{"models":[{"value":"sonnet","resolvedModel":"%s","supportedEffortLevels":[%s]}]}}}\n' \
  "${STUB_SONNET:-claude-sonnet-5-6}" "${STUB_EFFORTS-\"low\",\"medium\",\"high\",\"xhigh\",\"max\"}"
STUB
chmod +x "$work/bin/image/claude"

run() {
  out="$(env PATH="$work/bin:/usr/bin:/bin" MICOLD_CONTAINER_RUNTIME=docker "$@" "$SCRIPT" 2>&1)"
  rc=$?
}

ALL="git gh claude jq python3 mise uptime"
run STUB_HAS="$ALL"
check "an image with every listed executable passes" '[ "$rc" -eq 0 ] && grep -q "ok: gh in" <<<"$out"'

run STUB_HAS="git claude jq python3 mise uptime"
check "gh removed from the daemon image fails naming gh" '[ "$rc" -eq 1 ] && grep -q "MISSING: gh" <<<"$out" && ! grep -q "MISSING: git" <<<"$out"'

run STUB_HAS="git gh jq python3 mise uptime"
check "claude removed from the daemon image fails naming claude (#2190)" '[ "$rc" -eq 1 ] && grep -q "MISSING: claude" <<<"$out"'

run STUB_HAS=""
check "every missing executable is named, not only the first" 'grep -q "MISSING: git" <<<"$out" && grep -q "MISSING: gh" <<<"$out"'

run STUB_HAS="$ALL" MICOLD_SMOKE_DAEMON_IMAGE=other:tag
check "the image reference comes from MICOLD_SMOKE_DAEMON_IMAGE" 'grep -q "in other:tag" <<<"$out"'

# #2247: the tools a session needs (jq python3 mise uptime) are listed `daemon session` and smoked too.
for tool in jq python3 mise uptime; do
  run STUB_HAS="${ALL/ $tool/}"
  check "$tool removed from the daemon image fails naming $tool (#2247)" '[ "$rc" -eq 1 ] && grep -q "MISSING: $tool" <<<"$out" && grep -q "the image lacks: $tool\$" <<<"$out"'
done

printf 'jq daemon session\ncargo host session # through mise\n' >"$work/three.list"
run STUB_HAS="jq" MICOLD_IMAGE_BINARIES_LIST="$work/three.list"
check "a three-field row is smoked and a host row with session is not (#2247)" '[ "$rc" -eq 0 ] && grep -q "ok: jq in" <<<"$out" && ! grep -q "cargo" <<<"$out"'

printf '# nothing\nssh host\n' >"$work/empty.list"
run STUB_HAS="" MICOLD_IMAGE_BINARIES_LIST="$work/empty.list"
check "a list with nothing to check fails instead of passing" '[ "$rc" -eq 1 ] && grep -q "names no executable" <<<"$out"'

check "host entries are never run" '! grep -q "ssh" <<<"$(STUB_HAS="$ALL" PATH="$work/bin:/usr/bin:/bin" MICOLD_CONTAINER_RUNTIME=docker "$SCRIPT" 2>&1)"'

# #2981: the image's Claude Code must resolve "sonnet" to Sonnet 5.6, asked offline.
run STUB_HAS="$ALL"
check "the daemon image's claude resolving sonnet to 5.6 passes (#2981)" '[ "$rc" -eq 0 ] && grep -q "ok: sonnet is claude-sonnet-5-6" <<<"$out"'

run STUB_HAS="$ALL" STUB_SONNET=claude-sonnet-5-5
check "an older sonnet fails naming what it resolved to (#2981)" '[ "$rc" -eq 1 ] && grep -q "claude-sonnet-5-5" <<<"$out"'

run STUB_HAS="$ALL" STUB_EFFORTS='"low","medium","high"'
check "a sonnet missing effort levels fails (#2981)" '[ "$rc" -eq 1 ] && grep -q "xhigh" <<<"$out"'

run STUB_HAS="$ALL" STUB_SILENT=1
check "a claude that answers nothing fails (#2981)" '[ "$rc" -eq 1 ] && grep -q "FAILED" <<<"$out"'

# #2981: the three places that pin Claude Code ship one version.
pins="$({
  sed -n 's/^ARG CLAUDE_CODE_VERSION=//p' "$ROOT/packaging/orchestrator/Dockerfile" "$ROOT/packaging/sandbox/Containerfile"
  sed -n 's/.*"@anthropic-ai\/claude-code", "\([0-9.]*\)".*/\1/p' "$ROOT/crates/micold-core/src/fleet/provision/ai_cli.rs" | head -n 1
})"
out="$pins" rc=0
check "both images and the on-demand install pin the same Claude Code (#2981)" '[ "$(wc -l <<<"$pins")" -eq 3 ] && [ "$(sort -u <<<"$pins" | wc -l)" -eq 1 ]'

echo "$cases cases, $failures failed"
[ "$failures" -eq 0 ]
