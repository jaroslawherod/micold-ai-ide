#!/usr/bin/env bash
# Drives scripts/image-smoke.sh (#2126 T022, FR-020, SC-009) with a stub container runtime: the
# stub's image holds only the executables in STUB_HAS. Removing `gh` from the daemon image must
# fail the smoke test naming `gh`. No container runtime needed.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/image-smoke.sh"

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
    while [ "$#" -gt 0 ]; do
      [ "$1" = --entrypoint ] && { bin="$2"; break; }
      shift
    done
    case " ${STUB_HAS:-} " in *" $bin "*) exit 0 ;; *) echo "exec: \"$bin\": executable file not found" >&2; exit 127 ;; esac ;;
esac
STUB
chmod +x "$work/bin/docker"

run() {
  out="$(env PATH="$work/bin:/usr/bin:/bin" MICOLD_CONTAINER_RUNTIME=docker "$@" "$SCRIPT" 2>&1)"
  rc=$?
}

run STUB_HAS="git gh claude"
check "an image with every listed executable passes" '[ "$rc" -eq 0 ] && grep -q "ok: gh in" <<<"$out"'

run STUB_HAS="git claude"
check "gh removed from the daemon image fails naming gh" '[ "$rc" -eq 1 ] && grep -q "MISSING: gh" <<<"$out" && ! grep -q "MISSING: git" <<<"$out"'

run STUB_HAS="git gh"
check "claude removed from the daemon image fails naming claude (#2190)" '[ "$rc" -eq 1 ] && grep -q "MISSING: claude" <<<"$out"'

run STUB_HAS=""
check "every missing executable is named, not only the first" 'grep -q "MISSING: git" <<<"$out" && grep -q "MISSING: gh" <<<"$out"'

run STUB_HAS="git gh claude" MICOLD_SMOKE_DAEMON_IMAGE=other:tag
check "the image reference comes from MICOLD_SMOKE_DAEMON_IMAGE" 'grep -q "in other:tag" <<<"$out"'

printf '# nothing\nssh host\n' >"$work/empty.list"
run STUB_HAS="" MICOLD_IMAGE_BINARIES_LIST="$work/empty.list"
check "a list with nothing to check fails instead of passing" '[ "$rc" -eq 1 ] && grep -q "names no executable" <<<"$out"'

check "host entries are never run" '! grep -q "ssh" <<<"$(STUB_HAS="git gh claude" PATH="$work/bin:/usr/bin:/bin" MICOLD_CONTAINER_RUNTIME=docker "$SCRIPT" 2>&1)"'

echo "$cases cases, $failures failed"
[ "$failures" -eq 0 ]
