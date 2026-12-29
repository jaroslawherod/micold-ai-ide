# #3150 handover (remove this file before the PR is merged)

Branch `task-abc6dcda`, bug flow, phase IMPLEMENT. No PR yet.

Done: commit b5d438b14 (diff dedupe, one row per session, feed survives a panicked/hung pass, form keeps
auto_start/max_waiting_in_plan). Review A (fresh context) ran: 3 findings. Fixed in the commit after it:
(1) a failed first pass left subscribers on an empty snapshot, (3) `subscribed` reply carried the old epoch.
Not fixed: (2) low: with two reachable daemons naming one session, the first by daemon id wins.

Left:
1. Verify the review fixes: `mise exec -- scripts/dev/build-lock.sh cargo test -p micold-orchestrator --lib -- platform::feed platform::ws`, clippy, fmt.
2. read_inbox; push; PR "... (#3150)", body "Refs #3150"; report_pr.
3. After merge: comment the shared cause on #3149 and #3150; tell coordinator per-read deadlines and
   failed-read logging in fleet/directory.rs are left to #3149 (I earlier said I would log them: not done).
4. Handoff: resolve #3150, `Tokens:` line, follow-ups (finding 2), report_done.
