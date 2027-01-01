# Working notes, task ec82eb70 (#3479). Delete this file before opening the PR.

## State
- Branch task-ec82eb70, pushed. No PR yet. Task phase: IMPLEMENT (second plan recorded).
- Owner scope: rootless daemonless podman in the agent's own container (no sidecar). Goals: Testcontainers + image
  builds on runc and later gVisor; kind on runc. CI job started by hand only, one job, legs in sequence.
- Proven and written up in docs/development/worker-container-engine.md. runc: all goals pass. gVisor: rootless
  podman fails unmodified Testcontainers (netavark netlink); Docker as root in the sandbox passes.

## Waiting for
Coordinator question b3944486-00fd-4541-8f87-4bdfecf1f2b2 (stop-and-ask): (a) podman on runc, Docker-as-root
on gVisor (recommended); (b) podman on both; (c) Docker on both. Read with read_inbox. Do not open the PR before it.

## Left
1. Apply the owner's answer (doc verdict; (c) means redoing the runc proof).
2. `bash scripts/tests/engine-proof.test.sh` passes; shellcheck was not run (not confirmed available).
3. Delete this file, check `git diff origin/main --stat`, merge origin/main, `gh pr create`
   (end body with the Claude Code attribution; "Closes #3479"), report_pr, then report_done.
   Mention in the PR: #3480-#3483 were written for a sidecar and need rewriting.
   The issue's acceptance text (neighbour container, podman remote) is superseded by the owner's messages.

## Running the CI job before merge
workflow_dispatch needs the file on main, so: `cp .github/workflows/flake-hunt.yml /tmp/flake-hunt.orig.yml`,
put engine-proof.yml (with `name: Flake hunt`) into flake-hunt.yml, push,
`gh workflow run flake-hunt.yml --ref task-ec82eb70 [-f legs="..."]`, then restore (currently restored).
