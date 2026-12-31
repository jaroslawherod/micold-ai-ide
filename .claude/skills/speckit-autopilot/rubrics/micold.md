# Rubric: this repository, for boardless runs

Added behind every rubric ([../tasks/review.md](../tasks/review.md)). The rubrics that moved to `flow/steps/` name no
repository; what a point of one says here beyond that stands below.

## Bug patch

- "The default branch" is `origin/main`.
- New behaviour in a patch (MAJOR) sends the run to the feature flow ([../flows/feature.md](../flows/feature.md)).

## Specification

- Edge cases cover concurrency as multi-session safety (Principle II) and browser differences (Principle VI).
- Each open `[NEEDS CLARIFICATION]` marker becomes a clarify question.

## Plan

- The Constitution Check table covers all eight principles; each justified violation is in Complexity Tracking.
- Tech choices name real crates and modules in this workspace: grep to confirm paths and types exist or are marked new.
- Kubernetes runtime (Principle IV): no runtime other than pods; state stays in the cluster (files on a persistent volume
  or PostgreSQL), and the kind stack needs no service outside it.
- The test strategy names core unit, client, geometry gates or the quickstart §B visual pass for each requirement.

## Tasks and milestones

- `speckit-analyze` findings are CRITICAL or HIGH by its own scale; test tasks before implementation is Principle I.
- The `## Milestones` section follows [../tasks/milestones.md](../tasks/milestones.md), and every user-guide task is in
  the milestone that ships its behaviour.

## Conformance (review B, feature flow, every milestone)

- Review A is the `code-review` skill at `high` (correctness bugs); review B is the subagent with this rubric.
- **Plan drift.** Run `scripts/autopilot/plan-drift.sh <feature-dir> M<K>` and report its output. `UNPLANNED` and `MISSING`
  paths are MAJOR unless `<feature-dir>/drift-M<K>.md` records the path with a reason, or the task line in tasks.md was
  updated to name it. Silent acceptance is not allowed.
- **Regression (a bugfix milestone, when B is run).** Run the regression test against `origin/main`. It must fail for the
  reason the BUG record gives, then pass on the branch.
- `tdd/cycle-log.md` shows red before green for each behaviour.
- **Constitution:** I tests first; II multi-session safety; IV runs only as Kubernetes pods, state stays in the cluster;
  VI `cfg` arms for all three OSes; VII the user guide is updated when behaviour is user-facing; VIII UI composes shared
  components rather than styling widgets.
- **Gate list.** Every task of the milestone has its *Gates run* and *Gates excluded* in the ledger, each with a result or
  a reason. A gate left out without a reason is MAJOR.
- **Leftovers** include `todo!()` and `dbg!`.

## Epic plan

- The reviewer reads the plan where it lives (`gh issue view <epic>` for `issue` mode, the PR's `plan.md` for `file` mode),
  never a summary.
- Each milestone fits one unit's cap (one PR; [../tasks/split-milestones.md](../tasks/split-milestones.md)).
