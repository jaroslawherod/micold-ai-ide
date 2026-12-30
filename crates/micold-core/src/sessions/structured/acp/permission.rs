//! Mapping an ACP `session/request_permission` onto the structured permission prompt (#2740 FR-007):
//! the request becomes a [`PromptCall`], the user's choice becomes the agent's option of the
//! matching kind.

use serde_json::{Map, Value};

use super::decode::{PermissionOption, PermissionRequest};
use super::encode::{encode_permission_cancelled, encode_permission_selected};
use crate::sessions::structured::permission::PromptCall;

/// How a permission request ended, as the agent is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionVerdict {
    /// Allow this once.
    Allow,
    /// Allow, and the agent need not ask again.
    AllowAlways,
    /// Refuse.
    Deny,
    /// Nobody answered: the turn or the process ended first.
    Cancelled,
}

/// The prompt's call for `request`: the tool is its title, its input the agent's `rawInput` (an
/// object, or the value under `value` when it is anything else).
pub fn permission_call(request: &PermissionRequest) -> PromptCall {
    let input = match serde_json::from_str::<Value>(&request.input) {
        Ok(Value::Object(map)) => map,
        Ok(Value::Null) | Err(_) => Map::new(),
        Ok(other) => Map::from_iter([("value".to_string(), other)]),
    };
    PromptCall {
        tool_name: request.title.clone(),
        input,
        tool_use_id: Some(request.tool_call_id.clone()).filter(|id| !id.is_empty()),
    }
}

/// The first option of `kind`.
fn option_of<'a>(options: &'a [PermissionOption], kind: &str) -> Option<&'a str> {
    options
        .iter()
        .find(|option| option.kind == kind)
        .map(|option| option.id.as_str())
}

/// The reply line to the agent's request `id`: the option of the verdict's kind (allow-always falls
/// back to allow-once, deny to reject-always), and a cancel when the agent offered none, so a
/// verdict never invents an option id and never allows what the user denied.
pub fn permission_reply(
    id: &Value,
    options: &[PermissionOption],
    verdict: PermissionVerdict,
) -> String {
    let wanted: &[&str] = match verdict {
        PermissionVerdict::Allow => &["allow_once", "allow_always"],
        PermissionVerdict::AllowAlways => &["allow_always", "allow_once"],
        PermissionVerdict::Deny => &["reject_once", "reject_always"],
        PermissionVerdict::Cancelled => &[],
    };
    wanted
        .iter()
        .find_map(|kind| option_of(options, kind))
        .map_or_else(
            || encode_permission_cancelled(id),
            |option| encode_permission_selected(id, option),
        )
}
