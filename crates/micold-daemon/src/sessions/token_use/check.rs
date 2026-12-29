//! `micold-daemon token-use-check` (#3141, analysis.md §8): what the analysis makes of one
//! recorded conversation, as figures and names, never text.

use std::path::Path;

use serde_json::Value;

/// The totals, sources, parts and `median_difference` of `file` and its `subagents/`, or the
/// steps' sizes.
pub fn check(file: &Path, sizes: bool) -> std::io::Result<Value> {
    todo!("{file:?} {sizes}")
}
