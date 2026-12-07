# Contract: `scripts/image-binaries.list`

```
<binary> <image> [session] [# comment]
```

- `image`: `daemon` (installed in `Dockerfile.orchestrator --target daemon`, run with `--version` by `image-smoke.sh`) or `host` (not in an image).
- `session`: the preflight requires it and `scripts/autopilot/*.sh` call it.
- Readers: `image-smoke.sh` (`binary image _`), `image_binaries.rs` (first word), `preflight.sh` (the `session` rows), `preflight-tool-list.test.sh` (drift: every tool name in `preflight.sh` and `supervisor.sh` calls is a `session` row, and the reverse).
- New rows: `jq`, `python3`, `mise`, `uptime` as `daemon session`; `cargo` as `host session` (through `mise`); `git`, `gh` gain `session`.
