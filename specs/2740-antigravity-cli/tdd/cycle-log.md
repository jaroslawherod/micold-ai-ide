# TDD cycle log, #2740 M1 part A

Red-then-green order is the commit pairs (test commit first, fails for the reason named).

| Behavior | Red | Green |
|---|---|---|
| T005/T006 Antigravity variant, terminal refusal, picker filter | 803b2e902 | 534f68205 |
| T007 Claude goldens | characterization: pass on first run by design (pin existing behaviour before T008) | 121628edb |
| T008 StructuredBackend seam | 4f6bd5837 | 34ba10117 |
| T002 fake agy ACP exchange | c0a077eaa | eca6fbe15, 019a8b43d |
| F1 Antigravity switch to Terminal refused (`Ok Ack` instead of Refused) | 868b7d048 | cc2c32a0a |
| F3 not advertised/accepted by name (core enum+parser, orchestrator lookup) | 87dda7dca | 7fdba6d59 |
| F5 string request id echoed by the fake | coverage gap on an existing branch: passed on first run | 7fdba6d59 |
| T012-T017 M2a controls (capabilities, cancel, steer, setters, permissions) | not kept: tests and code written together in one pass (honest gap); each behaviour has a test in acp_controls.rs / agy_controls.rs | see the M2a commit |
