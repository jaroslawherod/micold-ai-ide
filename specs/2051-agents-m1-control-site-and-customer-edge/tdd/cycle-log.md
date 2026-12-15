# TDD cycle log, M1 (#2051)

Exceptions, stated plainly: M1 was written over three units; the daemon code (`edge_registry`, `edge_controller`, link routing, `edge` subcommand) was committed as WIP before it compiled, and its integration tests (`edge_enroll.rs`, `edge_controller.rs`) landed in the following commit, so red-before-green is not visible in git history for those. Their value was checked afterwards instead:

| Behaviour | Test | Evidence |
|---|---|---|
| New edge is `Offline(NeverConnected)`; link makes `Online`; drop `Offline(LinkClosed)`; `CertificateExpired`; `lastSeen` throttle 15 s; foreign status overwritten | `tests/edge_controller.rs` (5) | green; first run failed to build only for a missing `[[test]]` entry |
| Bound token enrolls and links; second enrollment of a bound name refused; no `Edge` -> `CertificateNotEnrolled`; no `edge-mcp` -> `KindMismatch`; second link -> `DuplicateName`; edge link without certificate refused | `tests/edge_enroll.rs` | first run red: the second-enrollment test panicked at token creation (the service already refuses a second token), test corrected to treat that as the refusal; the certificate-less link case was added after review A found the gap (red by reading: `certify` returned `Linked(None)`) |
| Committed CRD equals `crd()` | `committed_crd_matches_the_generated_one` | red until `edge.yaml` generated |
| rfc3339 round trip | `edge_controller::tests` | red on the first expected string (`09:33:20` vs `10:13:20`), fixed |
