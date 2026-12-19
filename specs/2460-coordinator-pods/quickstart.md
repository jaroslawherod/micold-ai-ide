# Quickstart: validating coordinator pods and the state area

Prerequisites: M12a (#2451) merged; kind tools (`scripts/install-kube-tools.sh kind kubectl helm websocat`); the
e2e images (`scripts/e2e-images.sh`). Requests go over `/api/ws` ([contracts/coordinator-api.md](contracts/coordinator-api.md)).

- Steps C1 to C3 (state area, no dedicated pod) run in the existing `provisioner` shard, whose release uses backend
  `pod` (`ci/provisioner.yaml`), so a created coordinator gets no dedicated pod there (US1.4) in every milestone:
  `scripts/e2e-kind-coordinator-area.sh`, sourced by `scripts/e2e-kind.sh` after the provisioner steps when
  `MICOLD_E2E_PROVISIONER=1`.
- Steps C4 to C9 run in a new `coordinator` shard (`MICOLD_E2E_COORDINATOR=1`, `scripts/e2e-kind-coordinator.sh`,
  release values `ci/listener.yaml` plus the new `ci/coordinator.yaml` with the bounds of research R11: enrol 30 s,
  relink 150 s; worst case 20.5 min of the 25 min timeout, R11 *Budget*).

## Fast loop (no cluster)

- `mise run test-core`: transition rules, series and bounds, briefing text (data-model.md *Core types*).
- `scripts/build-lock.sh cargo test -p micold-daemon --test main state_area` and `--test orchestrator coordinator_`:
  area on a real git repo in a temp dir, in-process orchestrator with `FakeInstances` and fake clock.

## Kind steps (one per milestone; each fails without its milestone)

| step | milestone | does | expect |
|---|---|---|---|
| C1 | 1 | add and start a provisioned daemon (no coordinator); `create_coordinator {c1,[]}`; `start_coordinator_session {c1, daemon}` | session in `…/coordinator-areas/<id>/.claude/worktrees/state` (kubectl exec), layout of FR-017, briefing says no projects |
| C2 | 1 | write `notes/a.md` and `decisions.md` in the area (kubectl exec); wait 5 s; restart the daemon on the same volume (`stop_provisioned_daemon`, which names the coordinator session for confirmation and is then confirmed, then `start_provisioned_daemon`, #1957: a stop keeps the claim); `start_coordinator_session` again | both files present, `git log` in the area shows one commit each, the new answer has `area_created: false`; a further `start_coordinator_session` is `occupied` |
| C3 | 1 | `remove_coordinator c1` | area directory gone on the daemon; the daemon stays |
| C4 | 2 (4) | `create_coordinator {c2,[P]}`; then write `notes/old.md` in c2's area (kubectl exec); from M4, wait for the backup | one `DaemonInstance` role `coordinator`, pod resources = template coordinator entry; `get_coordinator_runtime` reaches `running` within 180 s; one session on it; from M4: within 30 s of the `notes/old.md` commit, `get_coordinator_runtime.backup.head` equals `git rev-parse state` in the area (SC-008) |
| C5 | 2 | from C4, start a structured session in P on c2's daemon through the client API | no new instance; one unit row attributed to c2 |
| C6 | 2 | patch the template image to a tag that does not exist; `create_coordinator {c3,[]}`; once c3 is `failed`, patch the template image back to the e2e image (before the leak check and before C7, whose recovery uses the template) | exactly 3 instances created over time, then `failed` cause `coordinator.pod.not_enrolled`; nothing of c3 left within 60 s; `stop`/`remove` of c2's daemon refused `coordinator_owned` |
| C7 | 3 (5) | delete c2's pod and claim together (the pod and its volume are gone) | within the bound: `running`, a new instance, the old gone, one session, briefing names P and the C5 unit, no daemon id in it. Until M5: the new area (kubectl exec) holds only the initial layout of FR-017, no `notes/old.md`, and only a new area's commits (SC-007). From M5 (replaces that check): the new area holds `notes/old.md`, `git log` there shows its C4 commit and `git rev-parse state` is at or after the backup head from C4, and the briefing says the area was restored (FR-024, SC-008); without M5 this fails, since the area is new |
| C8 | 3 | restart the orchestrator while c2 runs; list instances every 2 s throughout | never more than one instance of c2; `running` again |
| C9 | 3 | `remove_coordinator c2` | within 60 s no instance, pod, Secret or claim of c2; runtime `removed` |

`scripts/e2e-inventory.txt` lists C1 to C9; `scripts/tests/e2e-images.test.sh` checks the shard is in the matrix.
