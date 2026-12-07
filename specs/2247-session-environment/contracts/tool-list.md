# Contract: `scripts/image-binaries.list`

```
<binary> <image> [session] [# comment]
```

- `image`: `daemon` (installed in `Dockerfile.orchestrator --target daemon`, run with `--version` by `image-smoke.sh`) or `host` (not in an image).
- `session`: the preflight requires it and `scripts/autopilot/*.sh` call it.
- Readers: `image-smoke.sh` (`binary image _`), `image_binaries.rs` (first word), `preflight.sh` (the `session` rows), `session-tool-list.test.sh` (drift).
- Drift extraction (research R5): fixed set `git gh jq python3 mise cargo uptime`; each one with a whole-word match (`grep -v '^[[:space:]]*#' "$f" | grep -qw -- "$name"`) in a `scripts/autopilot/*.sh`, and each name in `preflight.sh`'s `tools=(...)` / `tools+=` lines, is a `session` row or on the test's allow-list with a reason (`rust-analyzer`: optional, required by the preflight only with `PREFLIGHT_NEED_LSP=1`, not a `session` row); tools outside the set (coreutils/POSIX, `sysctl vm_stat`, `timeout`, `shellcheck`) are stated in the test header; the reverse direction checks every `session` row has a whole-word match in some script.
- New rows: `jq`, `python3`, `mise`, `uptime` as `daemon session`; `cargo` as `host session` (through `mise`); `git`, `gh` gain `session`.
