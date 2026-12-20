# CLAUDE.md

@AGENTS.md

Claude Code-specific guidance for this repository (shared rules are in `AGENTS.md`).

## Context & model pins (Claude Code)

- **Read with `Read`, not `sed -n`/`cat`/`head`/`tail`.** There is no Grep tool in this setup: find
  lines with `grep -n` in Bash, then `Read` with `offset`/`limit`.
- **Waits:** run `until …; do sleep 30; done` as one Bash call with `run_in_background` or a
  `Monitor`, and act when its notification arrives.
- **Explore** agents (locating code, tracing a call path): pinned to Haiku by
  `.claude/agents/Explore.md`.
- **Autopilot subagents** run as `autopilot-unit` (pinned to Sonnet), `autopilot-reviewer` and
  `autopilot-worker` in `.claude/agents/`. They drop unused tools (the Artifact schema alone is
  ~10k tokens per call on `general-purpose`).
- **Re-review rounds** (round 2+ of a spec, plan, tasks or diff review) and **conformance checks**:
  `model: "sonnet"`. First-round artifact reviews pass `model: "opus"` explicitly.
- **Forked skills** set `context: fork` + `model: sonnet` in frontmatter: `speckit-analyze`,
  `speckit-bugfix-verify`, `speckit-tdd-verify`. They see only their arguments, so pass paths and
  what to check. A spec-kit upgrade regenerates the `speckit-*` files; re-add those lines
  afterwards.

## Navigate Rust with the `LSP` tool before `grep`

**Use `LSP` by default for every Rust symbol question — it is the first tool, not a fallback.** It is
a deferred tool: load it once with `ToolSearch("select:LSP")`. If it crashes (`rust-analyzer ...
crashed with exit code 1`), the rustup toolchain is missing the component: run
`rustup component add rust-analyzer`, then use `LSP` again. Only fall back to `grep -n` after that.

The `rust-analyzer-lsp` plugin (`.claude/settings.json`) backs the `LSP` tool. For a Rust symbol it
answers in one call what `grep -n` plus several `Read`s answer in many, and it knows types and
trait impls, which text search does not. `filePath`, `line` and `character` are 1-based; find the
position with `grep -n` first.

- **Where is it defined / what is its type:** `goToDefinition`, `hover`.
- **Who uses it, before changing a signature or deleting it:** `findReferences`,
  `incomingCalls`. Do this before a rename or a removal; a `grep` misses macro-generated and
  trait-dispatched uses.
- **Which impl runs:** `goToImplementation` on the trait method.
- **What is in a file:** `documentSymbol`, then `Read` only the range you need, not the whole file.
- **Find a symbol by name:** `workspaceSymbol` with a non-empty `query`.

Use `grep -n` for strings, log messages, config keys, docs, shell scripts and anything that is not
Rust. If `LSP` reports no server or returns nothing (rust-analyzer still indexing, a file outside
the workspace), fall back to `grep -n` and do not retry. It does not replace `mise run gate`:
rust-analyzer's diagnostics are not CI's clippy.
