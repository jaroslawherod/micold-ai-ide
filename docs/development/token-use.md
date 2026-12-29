# Token use: the files of the CLI

The daemon reads the figures of the page *Token use* from the files that Claude Code writes, not from the model's API. A new
CLI version can change them, so this page says what is read, how to record new fixtures and what to do when the check
fails. The rules are in `specs/3141-token-usage-dashboard/contracts/analysis.md`; the code is
`crates/micold-core/src/sessions/token_use/` (pure analysis) and `crates/micold-daemon/src/sessions/token_use/` (files).

## What is read

| File | What it gives |
|---|---|
| `~/.claude/projects/<directory>/<conversation>.jsonl` | `assistant` lines: the usage of each request. `user` lines: messages and tool results. `attachment` lines: `prompt_snapshot` (system prompt, tools), `instructions`, `skill_listing`, `agent_listing_delta`, `deferred_tools_delta`, hook output |
| `<conversation>/subagents/*.jsonl`, with `.meta.json` | the same for each subagent |
| `result` lines of the stream, and `cost-state` | the totals that the CLI reports, subagents and compaction included |

An unreadable line and an unknown `type` are skipped, so a new kind of record only makes *not explained* larger. The
totals need `message.usage` alone.

## Checking one conversation

```sh
micold-daemon token-use-check <conversation.jsonl>          # totals, sources, parts
micold-daemon token-use-check <conversation.jsonl> --sizes  # sizes only, no text
```

## Recording new fixtures

The fixtures in `crates/micold-core/tests/fixtures/transcripts/` come from the CLI working against a stand-in API, so no
account is needed and the usage figures are the stand-in's. Its `README.md` names the CLI version, how the files are
sanitized and the one-liner that prints their sums. To record again, run `claude -p` with `ANTHROPIC_BASE_URL` set to
`micold-fake-model` (`cargo build -p micold-e2e --bin micold-fake-model`; rules in
`crates/micold-e2e/src/sessions/fake_model.rs`, with `usage` for chosen figures) and `HOME` set to an empty directory,
then sanitize as the README says and update the expected figures of `token_use_transcripts.rs`.

## When the smoke check fails

`scripts/checks/token-use-smoke.sh <daemon image>` runs in CI beside the flow plugin's check, when the images, the script
or the analysis changed. The image's real `claude` loads a deferred tool, runs a subagent and reports chosen usage
figures; `token-use-check` must give their sums, and the role prompt, the `CLAUDE.md`, the tool and the subagent must be
there. A red run usually follows a new CLI version:

1. Run it locally, or `token-use-check` on a conversation of the new version.
2. A wrong total: a request's usage moved or is repeated differently. Fix `token_use/transcript.rs`.
3. A part that is missing: an attachment or a line changed its shape. Fix `token_use/context.rs`.
4. Record the fixtures again from the new version, and set the version in their README and in the two images.
