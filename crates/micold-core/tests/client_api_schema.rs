//! The checked-in client API schema is the one the Rust wire types generate (#1732, FR-009, FR-010,
//! SC-004). Regenerate it, and the TypeScript types made from it, with `scripts/dev/api-types.sh`.

use micold_core::platform::client_api::schema;

const CHECKED_IN: &str = "../../packages/protocol/schema/client-api.schema.json";

#[test]
fn the_checked_in_schema_equals_the_generated_one() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(CHECKED_IN);
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}; run scripts/dev/api-types.sh", path.display()));
    assert!(
        committed == schema::document(),
        "{} is stale; run scripts/dev/api-types.sh",
        path.display()
    );
}

#[test]
fn the_schema_names_both_frame_types_and_the_feed_types() {
    let value = schema::value();
    let definitions = value["definitions"].as_object().expect("definitions");
    for name in [
        "ClientRequest",
        "ServerMessage",
        "Snapshot",
        "Change",
        "Entity",
        "EntityRef",
        "ContentEntry",
    ] {
        assert!(definitions.contains_key(name), "missing definition {name}");
    }
    assert_eq!(value["anyOf"].as_array().map(Vec::len), Some(2));
}

/// #2174 T036 (FR-022, contracts/location-parent.md Hop 2): a location names its parent worktree's
/// location by an optional `parent_id`.
#[test]
fn a_location_has_an_optional_parent_id() {
    let value = schema::value();
    let location = &value["definitions"]["Location"];
    assert_eq!(
        location["properties"]["parent_id"]["type"],
        serde_json::json!(["string", "null"]),
        "{location}"
    );
    let required = location["required"].as_array().expect("required");
    assert!(
        !required.iter().any(|r| r == "parent_id"),
        "optional: {location}"
    );
}

/// #3074 T005 (contracts/client-api.md): a provisioned row says that its daemon can never link again
/// by an optional `lost`, which a row that does not leave out.
#[test]
fn a_provisioned_row_has_an_optional_lost() {
    let value = schema::value();
    let row = &value["definitions"]["ProvisionedSummary"];
    assert_eq!(row["properties"]["lost"]["type"], "boolean", "{row}");
    let required = row["required"].as_array().expect("required");
    assert!(!required.iter().any(|r| r == "lost"), "optional: {row}");
}

/// #3001: a session's input and the interrupted mark are in the schema.
#[test]
fn the_schema_names_the_session_input_types_and_its_push() {
    let value = schema::value();
    let definitions = value["definitions"].as_object().expect("definitions");
    for name in ["SessionInputView", "TurnView", "StopView", "QueuedView"] {
        assert!(definitions.contains_key(name), "missing definition {name}");
    }
    assert!(definitions["ContentEntry"]["properties"]["interrupted"].is_object());
    assert!(value.to_string().contains("\"session_input\""));
}

/// #2351 T005: a session's commands are in the schema, and so their generated TypeScript types.
#[test]
fn the_schema_names_the_session_command_types_and_the_commands_push() {
    let value = schema::value();
    let definitions = value["definitions"].as_object().expect("definitions");
    for name in ["SessionCommand", "TerminalReason"] {
        assert!(definitions.contains_key(name), "missing definition {name}");
    }
    assert!(
        schema::document().contains("\"transcript_commands\""),
        "the transcript_commands tag"
    );
}

/// The `oneOf` arm of `ClientRequest` whose `type` is `kind`.
fn request_arm(value: &serde_json::Value, kind: &str) -> serde_json::Value {
    value["definitions"]["ClientRequest"]["oneOf"]
        .as_array()
        .expect("oneOf")
        .iter()
        .find(|arm| arm["properties"]["type"]["const"] == kind)
        .cloned()
        .unwrap_or_else(|| panic!("no request type {kind}"))
}

/// #2341 T010 (contracts/client-api.md): a registry project carries its tracker and whether a
/// Jira token is saved (never a value); a patch carries the tracker; the token is set, and the
/// notice dismissed, by identity.
#[test]
fn a_project_carries_its_tracker_and_its_jira_token_is_set_by_identity() {
    let value = schema::value();
    let definitions = &value["definitions"];
    let project = &definitions["RegistryProject"]["properties"];
    assert!(project.get("tracker").is_some(), "{project}");
    assert_eq!(project["jira_token_saved"]["type"], "boolean", "{project}");
    assert!(
        definitions["ProjectPatch"]["properties"]
            .get("tracker")
            .is_some(),
        "{}",
        definitions["ProjectPatch"]
    );
    let set = request_arm(&value, "set_project_jira_token");
    assert!(set["properties"].get("project").is_some(), "{set}");
    assert!(set["properties"].get("token").is_some(), "{set}");
    let dismiss = request_arm(&value, "dismiss_tracker_notice");
    assert!(dismiss["properties"].get("project").is_some(), "{dismiss}");
}

/// #2492 FR-007 (US2): Kubernetes is the only runtime, so the client API names no sandbox, no SSH
/// or container daemon, no `host` daemon kind and no remote host. The startup script's
/// `once_per_container` value stays: a pod daemon's script runs once per container.
#[test]
fn the_schema_names_no_removed_runtime() {
    let text = schema::document().to_lowercase();
    let text = text.replace("once_per_container", "");
    for word in ["sandbox", "ssh", "container", "remote_host", "`host`"] {
        assert!(
            !text.contains(word),
            "the client API schema still names `{word}`"
        );
    }
}
