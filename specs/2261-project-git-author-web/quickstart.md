# Quickstart: verify #2261

A. Automated: `cd apps/client && npm test -- gitAuthor` (jest), and `MICOLD_E2E_SUITES=tokens scripts/e2e-kind.sh`
(needs docker or podman, kind, kubectl, helm).

B. Visual pass: open Settings with the mock API, find *Projects*, the project row shows *No git author*;
type a name and `ada@example.org`, press *Save git author for app*: the row shows the author; reload
keeps it (real orchestrator). Type `ada` as email: the email field names the error, no request leaves.
Press *Clear git author for app*: the row shows *No git author*. Switch to Polish: every new label
is translated.
