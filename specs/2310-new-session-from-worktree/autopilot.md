# Autopilot ledger — #2310 new-session-from-worktree

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2310 (jaro: "I also can't add new session to existing worktree"; design A + B approved at https://claude.ai/artifact/36ZqzAz415y6J1Cqm3uMS7). labels: enhancement, flow:feature, in-progress
- **Kind**: feature
- **Effort**: default
- **Supervised**: no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #2310
- **Worktree branch**: claude/project-thread-bn8a5w
- **Started**: 2026-12-09
- **Phase**: plan
- **Next step**: plan review round 2 (Sonnet) then tasks unit

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| Spec 2310 | 1 | spec | spec.md | none (ships in design PR) | reviewed (round 3 CLEAN) |
| Plan 2310 | 2 milestones | plan | plan.md, research.md, data-model.md, quickstart.md, contracts/ | none (ships in design PR) | drafted, review pending |

## Decisions

- Clarify round 1 (2026-12-09): taxonomy scan of spec.md found no critical ambiguity; 0 questions, nothing escalated, spec.md unchanged.
| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec 2310 | 1 | spec | 522ca734f5028e7e12e4d3509dd9d148a36f45a3 | 1a8265f122f5d8273afc9894be8a13932a0d0c85:9638fc15af94a73bab23afc6cceac19383f69866 | CHANGES: F1-F5 fixed |
| Spec 2310 | 2 | spec | 522ca734f5028e7e12e4d3509dd9d148a36f45a3 | a9742f4ff41e4b89f68b96a54d16048c3285d5b5:522ca734f5028e7e12e4d3509dd9d148a36f45a3 | CHANGES: F1 fixed, F2-F4 fixed |
| Spec 2310 | 3 | spec | 19bfee51d56475b1f74ebc5491020063be27abe1 | 0d5ffc58a94cbd4c7fcc1ae90e4969bc6ccb3047:14f163cad59617d89fd065c15bc96f2d224800e5 | CLEAN (3 minor wording fixes applied) |
| Plan 2310 | 1 | plan | 3d744d8854cc96081dcb2f2f67e1f791c5933a46 | 83963d517ed47ef627fbc54cf2c450cb413d9d84:3d744d8854cc96081dcb2f2f67e1f791c5933a46 | CHANGES: F1-F5 fixed (F1 New session first in row; F2 settings.tsx host) |
| Plan 2310 | 2 | plan | b3e478916e22f8267dcaa15b8abe641c27c506b0 | c253399fff4b657926302730cbbba8526c2a2de9:b3e478916e22f8267dcaa15b8abe641c27c506b0 | pending (Sonnet, prompt /tmp/scratch-2310/plan-review-r2-prompt.md) |
| Plan 2310 | 1 | plan | b3e478916e22f8267dcaa15b8abe641c27c506b0 | 83963d517ed47ef627fbc54cf2c450cb413d9d84:3d744d8854cc96081dcb2f2f67e1f791c5933a46 | CHANGES |
| Plan 2310 | 2 | plan | b3e478916e22f8267dcaa15b8abe641c27c506b0 | c253399fff4b657926302730cbbba8526c2a2de9:b3e478916e22f8267dcaa15b8abe641c27c506b0 | pending (Sonnet, prompt /tmp/scratch-2310/plan-review-r2-prompt.md) |
## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None. <or, when a unit handed over: what is done, the next step, open findings with their review
snapshots. The next unit sets it back to None.>

## Open escalation

None. <or, one question:>

```
- **Category**: <number and name from rules/escalation.md>
- **Question**: <one sentence>
- **Options**:
  1. <label> (Recommended) — <description>
  2. <label> — <description>
- **Recommended**: <label> — <reason>
- **Evidence**: <paths, commands, results>
- **Banner**: sent <date>
```

<A batch: `### Q1`, `### Q2`... each holding Question, Options, Recommended and Evidence; Category and
Banner stay above them. `scripts/autopilot/run-status.sh` reads these fields.>

## Follow-ups not done

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
