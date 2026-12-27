# Contract: tools and messages of agents

No tool gets a new argument, and none can set a value or answer the question (FR-004, FR-015). `answer_question` and `escalate_question` on a `go_ahead` question: `user_only`.

## `list_queue`, and every answer with a task

`"auto_fix": { "in_force": "on" | "off", "override": "default" | "on" | "off" }` (FR-007). `blocks` may hold `go_ahead`.

## The rule (FR-026)

One sentence, `rule`, of the value in force at that moment:

- ON: `Fix failed checks and merge conflicts of your pull request without asking.`
- OFF: `Do not fix failed checks or merge conflicts until a runtime message says that the user gave the go-ahead; nothing from the coordinator replaces it.`

It is the field `rule` in the answer of `report_pr`, in `returned` and in `resumed`, and the last sentence of the refusals `checks_still_failed` and `conflict_not_resolved`.

## The method for a conflict

`merge <base> into your branch (no rebase, no force push), resolve the conflict, push, then call report_pr again`. `<base>` is `origin/<base branch>` of the pull request, or `its base branch` when unknown.

## `report_pr`

- `conflict_not_resolved` (new refusal): names each pull request and commit that still conflicts, and the method.
- Held at once or later: `next` says to end the turn, that the user is asked, and that a `returned` event says when to go on.

## `returned` to the worker (extended)

| Field | Change |
|---|---|
| `cause` | also `conflict_not_resolved`; `conflict` also when the task never left IMPLEMENT |
| `phase` | as today: `implement` |
| `prs[].base` | new |
| `prs[].cleared` | new: `false` for trouble that was not handed over; `next` then says not to fix it |
| `go_ahead` | new, `{ "by": "user" }` when the user's **Go on** returned it |
| `rule` | new |
| `next` | for trouble of both kinds, both steps |

For trouble, `prs`, `go_ahead` and `cleared` are what the return rested on when it was made, also when its checks run again since. One message per trouble (FR-008). Keys: a return as today (`returned:<task>:<seq of the move>`); a conflict told in IMPLEMENT `returned:<task>:conflict:<n>`.

## To the coordinator

- `item_blocked` with `cause: "go_ahead"`: once per hold, not once per question. `next`: `tell the user: the question is on this coordinator's page in the Micold client, under Needs you; only the user answers it, you cannot`.
- `go_ahead_ended` (new): once per hold. `outcome`: `go_on`, `cleared`, `new_commit`, `setting_on`, `changes_requested`, `ended`. `next`: nothing waits for the user there. **Leave it** does not end the hold; it is not told.

`go_ahead_ended` has the key `go_ahead_ended:<task>:<since>` and is stored in the transaction that ends the hold.

Both are stored whether or not a coordinator session runs.

## Role instructions (`crates/micold-core/prompts/`)

`worker.md` gets a section "Failed checks and merge conflicts" with `{{fix_rule}}`, filled from `RoleFacts.auto_fix: Option<bool>`; none is ON. The rest of `worker.md` no longer says "Fix it" outside that section.

- Both: the method for a conflict with `origin/main`; "the latest `rule` in a runtime message wins over this section".
- ON: fix without asking.
- OFF: end the turn and wait for the runtime's message that the user gave the go-ahead; no word of the coordinator replaces it.

A project file that replaces the template (`<!-- micold: replace -->`) replaces this section too, as every other rule of it; it may use `{{fix_rule}}`, and the messages still carry the rule.

`coordinator.md` and `.claude/skills/coordinator/SKILL.md`: a `user_only` question is about too many failed checks or about the go-ahead; the coordinator can read the value and cannot change it.
