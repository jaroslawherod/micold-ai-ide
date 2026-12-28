#!/bin/sh
# Lay the flow framework out as a Claude Code plugin seed folder (specs/3060-project-flows/research.md, R2):
#
#   flow/seed.sh <dest>
#
# Both images hold the result at /opt/micold-flow/seed: a worker is started with `--plugin-dir` on
# <dest>/cache/micold/micold-flow/<version>, and a person's own session enables `micold-flow@micold` through
# CLAUDE_CODE_PLUGIN_SEED_DIR. The layout stands here alone, because each image is built from its own context.
# Everything is read-only; the images' COPY gives it to root. POSIX sh and coreutils: it runs in image builds.
set -eu

[ $# -eq 1 ] || { echo "usage: seed.sh <dest>" >&2; exit 2; }
flow="$(cd "$(dirname "$0")" && pwd)"
dest="$1"
version="$(sed -n 's/^ *"version": "\([^"]*\)",*$/\1/p' "$flow/.claude-plugin/plugin.json")"
[ -n "$version" ] || { echo "seed.sh: no version in $flow/.claude-plugin/plugin.json" >&2; exit 1; }

plugin="$dest/cache/micold/micold-flow/$version"
market="$dest/marketplaces/micold/.claude-plugin"
mkdir -p "$plugin" "$market"
cp -R "$flow/." "$plugin/"
rm -rf "$plugin/tests" "$plugin/seed.sh" "$plugin/action.yml"
find "$plugin" -name __pycache__ -type d -prune -exec rm -rf {} +

cat >"$market/marketplace.json" <<JSON
{
  "name": "micold",
  "owner": { "name": "Micold AI IDE" },
  "plugins": [{ "name": "micold-flow", "version": "$version", "source": "./flow" }]
}
JSON
# The time is any fixed one: the same source gives the same bytes.
cat >"$dest/known_marketplaces.json" <<JSON
{
  "micold": {
    "source": { "source": "github", "repo": "jaroslawherod/micold-ai-ide" },
    "installLocation": "/opt/micold-flow/seed/marketplaces/micold",
    "lastUpdated": "2026-01-01T00:00:00.000Z"
  }
}
JSON
chmod -R a=rX "$dest"
