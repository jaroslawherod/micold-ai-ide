# Quickstart: verify #2327

Prerequisites: `mise trust` once in the worktree; `cargo` on `PATH` (see CLAUDE.md).

## Automated

```bash
mise run test-core                                                    # policy table: Default rename Proceed, delete Confirm
scripts/build-lock.sh cargo test -p micold-daemon --test mcp default  # Default-caller tool-server tests
scripts/build-lock.sh cargo test -p micold-daemon --test mcp_audit_log
mise run gate                                                         # before push
```

Expected: all pass; `grep -rn "Principle III" crates/micold-core/src/mcp crates/micold-daemon/src/mcp`
returns no refusal message, and no test asserts a Default caller is refused these tools.

## Text checks (SC-004)

```bash
grep -n "3.1.0" .specify/memory/constitution.md .specify/memory/constitution-history.md
grep -n -i "the tool server included\|Renaming and removing stay forbidden" .specify/memory/constitution.md   # no hits
grep -rn -e "(Default) is refused" -e "refused from there" crates                                                                       # no hits
grep -n -i "is refused$\|refused with that reason" docs/user-guide/agent-tools.md                            # no hits
```

## Manual (optional, a running daemon)

1. Start a Claude Code session in `default` of a project with a finished worktree `W`.
2. Ask it to call `rename_worktree` on `W`: the sidebar shows the new name, no dialog.
3. Ask it to call `delete_worktree` on `W`: the delete dialog appears; deny → `W` stays; repeat
   and allow → `W` and its branch are gone in every window.
