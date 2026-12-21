# Plan drift, M2

Paths changed that no M2 task names, and why:

- crates/micold-core/src/daemon_config/resolved.rs: `mcp_hide_from_other_daemons` in the resolved view (the T019 "ResolvedConfig exposes it").
- crates/micold-daemon/src/state.rs: `DaemonState::hidden_from_peers`, the one read of the setting for the target answer and the link.
- crates/micold-daemon/src/server.rs: the `PeerServe` arm now sends `peer_serve::answer` (PeerHidden before the call is read, T022).
- crates/micold-daemon/src/e2e_link.rs: struct-literal field for `LinkAnnouncement.hidden_from_peers`.
- crates/micold-daemon/src/orchestrator/mod.rs: struct-literal field for `LinkAnnouncement.hidden_from_peers`.
- crates/micold-daemon/src/orchestrator/watch.rs: struct-literal field for `LinkAnnouncement.hidden_from_peers`.
- crates/micold-daemon/tests/orchestrator/support.rs: struct-literal field for `LinkAnnouncement.hidden_from_peers`.
- crates/micold-daemon/tests/mcp_peer/main.rs: `Peer::start_with`, so a test prepares the state (a configuration) before the daemon links.

Planned paths not touched:

- orchestrator/peer.rs: no change needed; the candidates come from `Registry::peers_in_project`, which drops announced-hidden daemons online and offline, so a read of a hidden daemon already falls to the existing `not_found` and `PeerHidden` stays as the target-side backstop.
- validate.rs: `hide_from_other_daemons` is a plain boolean, so serde refuses a wrong type and an unknown key at parse; there is no value range for a rule to check.

Known window (not a drift): after `[mcp] hide_from_other_daemons` is switched on, the orchestrator's record learns it on the redial, at most about 250 ms of polling plus the redial delay later. The target answers `PeerHidden` from its own configuration in that window, so a read or list is still `not_found` or dropped; only a daemon that goes offline inside the window is named until its next announcement.

- crates/micold-daemon/src/orchestrator_link/dial.rs: `steady_peer` takes a `stop` future so a changed `[mcp]` value ends the link between frames, never mid-frame (T022, a8743b254).
- crates/micold-daemon/src/orchestrator/facts.rs: `hidden_from_peers: false` in the `LinkAnnouncement` literal of main's facts test, a field M2 added (merge fix, 12d4bcfd4).
