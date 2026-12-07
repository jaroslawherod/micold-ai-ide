# Contract: session git environment

- Input: `WorkOrder.git_identity: Option<GitIdentity>` (existing field).
- Output: for a session, shell or setup script in the order's `cwd`, exactly the four pairs of data-model.md in its environment, after any allowlisted variable (reserved, so none collides).
- Absent or invalid identity: no pair; `tracing::warn!("project <id> has no git identity: set it in the project settings")` and the same text in the order's acknowledgement, once per order.
- Guarantees: no file written; values never pass through a shell; a second task in another `cwd` has its own pairs; a resumed session gets them again because the orchestrator re-hands the order.
- Not covered: sandboxed sessions (#1002), daemons that do not take work orders.
