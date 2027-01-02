#!/usr/bin/env bash
# scripts/ci/playwright-install.sh retries a transient failure and gives up after the last try, and
# reuses the system packages cached in PLAYWRIGHT_DEB_CACHE (#3202).
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
dir="$(mktemp -d)"; trap 'rm -rf "$dir"' EXIT
failures=0
check() { if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "FAIL  $1 (got $2, want $3)"; failures=$((failures + 1)); fi; }

# A command that fails its first two calls, then succeeds.
cat > "$dir/flaky" <<SH
#!/usr/bin/env bash
n=\$(cat "$dir/n" 2>/dev/null || echo 0); echo \$((n + 1)) > "$dir/n"
[ "\$n" -ge 2 ]
SH
cat > "$dir/dead" <<'SH'
#!/usr/bin/env bash
exit 100
SH
chmod +x "$dir/flaky" "$dir/dead"
export PLAYWRIGHT_INSTALL_PAUSE=0
unset PLAYWRIGHT_DEB_CACHE

PLAYWRIGHT_INSTALL_CMD="$dir/flaky" scripts/ci/playwright-install.sh chromium 2>/dev/null && rc=0 || rc=$?
check "a transient failure is retried to success" "$rc" 0
check "it took three calls" "$(cat "$dir/n")" 3

PLAYWRIGHT_INSTALL_TRIES=2 PLAYWRIGHT_INSTALL_CMD="$dir/dead" scripts/ci/playwright-install.sh chromium 2>/dev/null && rc=0 || rc=$?
check "a permanent failure still fails the job" "$rc" 1

# The package cache. The install command sees what is already in apt's archive and downloads one more.
mkdir "$dir/archives" "$dir/conf" "$dir/debs"
export PLAYWRIGHT_APT_ARCHIVES="$dir/archives" PLAYWRIGHT_APT_CONF_DIR="$dir/conf" PLAYWRIGHT_SUDO= PLAYWRIGHT_APT_GET=true
cat > "$dir/apt" <<SH
#!/usr/bin/env bash
ls "$dir/archives" > "$dir/seen"
touch "$dir/archives/new_2_amd64.deb"
SH
chmod +x "$dir/apt"
touch "$dir/debs/old_1%3a1_amd64.deb"

PLAYWRIGHT_DEB_CACHE="$dir/debs" PLAYWRIGHT_INSTALL_CMD="$dir/apt" scripts/ci/playwright-install.sh webkit && rc=0 || rc=$?
check "an install with a cache succeeds" "$rc" 0
check "the cached package is in apt's archive before the install" "$(cat "$dir/seen")" "old_1%3a1_amd64.deb"
check "apt is told to keep its downloads" "$(grep -c 'Keep-Downloaded-Packages "true"' "$dir/conf/99-micold-keep-debs")" 2
check "the cache holds what the archive holds afterwards" "$(ls "$dir/debs" | tr '\n' ' ')" "new_2_amd64.deb old_1%3a1_amd64.deb "

# autoclean removes a superseded package; the cache drops it too.
cat > "$dir/autoclean" <<SH
#!/usr/bin/env bash
rm "$dir/archives/old_1%3a1_amd64.deb"
SH
chmod +x "$dir/autoclean"
PLAYWRIGHT_APT_GET="$dir/autoclean" PLAYWRIGHT_DEB_CACHE="$dir/debs" PLAYWRIGHT_INSTALL_CMD="$dir/apt" scripts/ci/playwright-install.sh webkit
check "a superseded package leaves the cache" "$(ls "$dir/debs")" "new_2_amd64.deb"

PLAYWRIGHT_APT_CONF_DIR="$dir/missing" PLAYWRIGHT_DEB_CACHE="$dir/debs" PLAYWRIGHT_INSTALL_CMD="$dir/apt" scripts/ci/playwright-install.sh webkit 2>/dev/null && rc=0 || rc=$?
check "a broken cache does not fail the install" "$rc" 0

# Every CI job that installs a browser takes its system packages from the cache, not from the mirror
# (#3368: the desk's row; #3411: client e2e real; #3518: the site build). `client-e2e` saves that cache on
# main; the others restore it.
jobs="$(awk '/^jobs:/ { on = 1; next } on && /^  [A-Za-z0-9_-]+:$/ { job = substr($1, 1, length($1) - 1); next }
  on && !/^ *#/ && /playwright-install\.sh / { print job }' .github/workflows/ci.yml | sort -u)"
job_text() { awk -v head="  $1:" '$0 == head { on = 1; next } on && /^  [A-Za-z0-9_-]+:$/ { exit } on' "${2:-.github/workflows/ci.yml}"; }
# The restore step's <field>, with the matrix browser read as chromium.
restore_field() { sed -n '/actions\/cache\/restore@/,/run:/ s/^ *'"$1"': //p' <<<"$2" | sed 's/\${{ matrix\.browser }}/chromium/'; }
web="$(job_text client-e2e)"
check "the browser-installing jobs are found" "$(grep -cx -e client-e2e -e client-e2e-real -e kube-prod-e2e <<<"$jobs")" 3
check_job() { # <job> <its text>
  local job="$1" text="$2" field want
  for field in path key restore-keys; do
    want="$(restore_field "$field" "$web")"
    check "$job restores the package cache: $field" "$(restore_field "$field" "$text")" "${want:-a value in client-e2e}"
  done
  check "$job's install uses the package cache" "$(grep -c 'PLAYWRIGHT_DEB_CACHE: /home/runner/.cache/apt-debs$' <<<"$text")" 1
}
for job in $jobs; do check_job "$job" "$(job_text "$job")"; done
site="$(job_text build .github/workflows/pages.yml)"
check_job "pages build" "$site"
check "the site build installs its browser through the script" "$(grep -c '^ *scripts/ci/playwright-install\.sh chromium$' <<<"$site")" 1
check "no workflow installs a browser around the script" "$(grep -h '^[^#]*playwright install' .github/workflows/*.yml | grep -vc 'PLAYWRIGHT_INSTALL_CMD:')" 0

exit "$failures"
