# The duplication budget

`mise run duplication` runs `jscpd` (exact clones) and `similarity-rs` (near-duplicate functions;
`cargo install similarity-rs`) and fails over the budgets set in `mise.toml`. It is not part of
`mise run gate`. Never raise a budget to land a change: extract the shared helper.
