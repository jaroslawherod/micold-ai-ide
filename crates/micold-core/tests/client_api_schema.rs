//! The checked-in client API schema is the one the Rust wire types generate (#1732, FR-009, FR-010,
//! SC-004). Regenerate it, and the TypeScript types made from it, with `scripts/api-types.sh`.

use micold_core::client_api::schema;

const CHECKED_IN: &str = "../../packages/protocol/schema/client-api.schema.json";

#[test]
fn the_checked_in_schema_equals_the_generated_one() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(CHECKED_IN);
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}; run scripts/api-types.sh", path.display()));
    assert!(
        committed == schema::document(),
        "{} is stale; run scripts/api-types.sh",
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
