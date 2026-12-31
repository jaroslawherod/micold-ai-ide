# Settle the doubts

Use the skill `speckit-clarify`. Run it again only when the last round changed or added a requirement. Take each question:

- **The repository settles it** (the constitution, an earlier specification, a contract, the code): answer it, record the
  answer with its evidence, and go on.
- **Otherwise the owner decides.** Ask the coordinator with `ask_coordinator`, all open questions at once, each with
  options, your recommendation first and the evidence. Write what does not depend on the answer while you wait, commit
  it, and end your turn.

When the answer has come, call `micold-flow answered`, then `micold-flow next`, and go on with this step. Commit what
does not depend on the answer before you end your turn. Record the owner's answers in the specification as decided by the owner. Commit the specification when no open
doubt is left.
