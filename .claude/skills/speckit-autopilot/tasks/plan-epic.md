# Task: write an epic's plan (plan unit)

When: the plan flow starts ([../flows/plan.md](../flows/plan.md)). Input: the epic (`flow:plan`
label or `plan #<n>`), its mode (`plan:issue` or `plan:file`, default `issue`), the tracker.

1. **Ledger** with `scripts/autopilot/schema.sh new ledger flow=<flow> issue=<n> slug=<slug> worktree_branch=<branch> input="<prompt>"` (add `supervised=true` for a supervised run; [../schemas/formats.md](../schemas/formats.md)) as
   `specs/quick/<YYYY-MM-DD>-<epic>-<slug>.autopilot.yml`, `flow: plan`, `issue` the epic. Write
   the mode and the tracker. Read the epic: `gh issue view <epic> --json title,body,labels`.
2. **Is it a plan task?** An epic that is one deliverable (one flow, one PR) is not: return `DONE` with
   `NEXT: <flow>` and no plan. A plan section already in the body is edited, not duplicated: this
   run is the new plan unit that changes it.
3. **Open questions.** Run `speckit-specify` over the epic text for scope and acceptance, and
   `speckit-clarify` for every question the repo cannot answer. Answers from the repo or the user are
   decisions in the plan. Nothing is guessed: a question that is the user's escalates (supervised:
   [../rules/supervised.md](../rules/supervised.md)).
4. **The plan.** Run `speckit-plan` for the design questions. Write the result as the `plan` template
   (`scripts/autopilot/schema.sh new plan`, [formats](../schemas/formats.md)): `goal`, `scope`,
   `out_of_scope`, `dependency_order`, `risks`, `decisions`, `mode`, `tracker`, `epic`. `jira_project`
   only when the epic names one.
5. **Milestones**: [split-milestones.md](split-milestones.md).
6. **Write it down.**
   - `issue` mode: `schema.sh validate plan <file>`, then `schema.sh render plan <file>` for the
     marked section; replace the span between `<!-- plan:start -->` and `<!-- plan:end -->` in the
     body (append it when there is none) and run `gh issue edit <epic> --body-file <file>`. Text
     outside the markers stays byte for byte. No branch work, no PR.
   - `file` mode: `specs/<epic>-<slug>/plan.md` holding the same sections, committed and opened as a
     PR ([pr.md](pr.md), title `docs(<epic>): plan <epic title> (#<epic>)`); the epic body gets a
     summary and the link.
7. Review: the orchestrator dispatches the Review unit next ([../flows/plan.md](../flows/plan.md)). Fix
   its findings and re-run it; a second round that still has a real finding escalates (category 5).

Hands on: return `DONE` with the PR (`file` mode) or `PR: none` (`issue` mode, the epic body edited);
the ledger's **Next step** says what runs next.
