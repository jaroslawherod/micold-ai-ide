# Plan drift, M2

`plan-drift.sh` reports two UNPLANNED and five MISSING paths for M2. None is a gap.

| Path | Why |
|---|---|
| `deploy/helm/micold/templates/_helpers.tpl` (UNPLANNED) | T014 names it; the script's path match skips the leading underscore. It is the milestone's helper file |
| `scripts/tests/lib/chart-render.sh` (UNPLANNED) | the shared harness (ok/fail/render/check) of the three new render tests T010-T012, so they do not copy chart-conformance's; `scripts/chart-check.sh` runs the new tests beside conformance |
| `ca_files.rs`, `link_listener.rs`, `enroll.rs`, `crates/micold-daemon/src/enroll.rs` (MISSING) | T009 only reads them; T020 decided no `--link-url` flag (ledger T009 record), so `enroll.rs` is not edited |
| `ci/default.yaml` (MISSING) | T018 confirms `chart-defaults` passes over it; the file stays `{}` |
