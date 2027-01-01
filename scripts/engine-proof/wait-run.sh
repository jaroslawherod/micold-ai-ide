#!/usr/bin/env bash
# Temporary: waits for the proof run of HEAD and saves each job's proof output to /tmp/proof-<job>.log.
repo=jaroslawherod/micold-ai-ide
sha=$(git rev-parse HEAD)
while :; do
  id=$(gh api "repos/$repo/actions/runs?head_sha=$sha" -q '[.workflow_runs[]|select(.name=="Engine proof")][0].id // empty')
  [ -n "$id" ] && break; sleep 10
done
echo "run $id"
until [ "$(gh api repos/$repo/actions/runs/$id -q .status)" = completed ]; do sleep 30; done
gh api "repos/$repo/actions/runs/$id/jobs?per_page=50" -q '.jobs[]|"\(.id) \(.conclusion) \(.name)"' | while read -r j c n; do
  name=$(echo "$n" | sed 's/.*(\(.*\)).*/\1/')
  gh api repos/$repo/actions/jobs/$j/logs | sed 's/^[^ ]*Z //' | sed -n '/^##\[group\]Run case/,/Post job cleanup/p' > /tmp/proof-$name.log
  echo "$name $c $(wc -l </tmp/proof-$name.log) lines"
done
