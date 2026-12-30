//! #2740 M2 T012 — `StructuredCapabilities` per provider, and the control encoders and decoders of
//! the generic ACP wire (cancel, setters, permission replies).
//!
//! **Unverified until T001**: the ACP shapes are the spec's, not a recording.

use micold_core::platform::protocol::messages::DaemonMsg;
use micold_core::platform::protocol::messages::StructuredCapabilities;
use micold_core::sessions::session::AiCli;
use micold_core::sessions::structured::acp::{
    advertised_controls, encode_permission_selected, encode_set_config_option, encode_set_mode,
    encode_set_model, AdvertisedControls,
};
use serde_json::{json, Value};

fn line(text: &str) -> Value {
    serde_json::from_str(text).expect("one JSON line")
}

#[test]
fn claude_keeps_every_control_and_agents_without_a_structured_mode_have_none() {
    let claude = AiCli::ClaudeCode.structured_capabilities();
    assert_eq!(claude, StructuredCapabilities::CLAUDE);
    assert!(
        claude.interrupt
            && claude.steer
            && claude.model_switch
            && claude.effort_switch
            && claude.mode_switch
            && claude.permission_prompts
            && claude.images
    );
    assert_eq!(
        AiCli::Codex.structured_capabilities(),
        StructuredCapabilities::NONE
    );
}

#[test]
fn antigravity_offers_cancel_prompts_and_modes_but_no_steer_model_effort_or_pictures() {
    let agy = AiCli::Antigravity.structured_capabilities();
    assert!(agy.interrupt && agy.permission_prompts && agy.mode_switch);
    assert!(!agy.steer && !agy.model_switch && !agy.effort_switch && !agy.images);
}

#[test]
fn the_flags_serialise_by_name_and_ride_the_availability_answer() {
    let json = serde_json::to_value(StructuredCapabilities::ACP).unwrap();
    assert_eq!(json["interrupt"], true);
    assert_eq!(json["model_switch"], false);
    let all: Vec<_> = AiCli::ALL
        .into_iter()
        .map(|cli| (cli, cli.structured_capabilities()))
        .collect();
    assert_eq!(
        all.iter().map(|(cli, _)| *cli).collect::<Vec<_>>(),
        AiCli::ALL.to_vec()
    );
    let answer = DaemonMsg::AiCliAvailability {
        req: 1,
        available: vec![AiCli::ClaudeCode],
        env: None,
        capabilities: all.clone(),
    };
    let bytes = postcard::to_stdvec(&answer).unwrap();
    let back: DaemonMsg = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(back, answer);
}

#[test]
fn setters_encode_as_acp_requests_and_a_permission_choice_as_its_option() {
    let set = line(&encode_set_mode(7, "s1", "bypass"));
    assert_eq!(set["method"], "session/set_mode");
    assert_eq!(
        set["params"],
        json!({"sessionId": "s1", "modeId": "bypass"})
    );
    let option = line(&encode_set_config_option(8, "s1", "mode", "plan"));
    assert_eq!(option["method"], "session/set_config_option");
    assert_eq!(option["params"]["configId"], "mode");
    assert_eq!(option["params"]["value"], "plan");
    let model = line(&encode_set_model(9, "s1", "gem-2"));
    assert_eq!(model["method"], "session/set_model");
    assert_eq!(model["params"]["modelId"], "gem-2");
    let picked = line(&encode_permission_selected(&json!(900), "allow-once"));
    assert_eq!(picked["id"], 900);
    assert_eq!(
        picked["result"]["outcome"],
        json!({"outcome": "selected", "optionId": "allow-once"})
    );
}

#[test]
fn a_session_result_advertises_only_the_setters_it_names() {
    assert_eq!(
        advertised_controls(&json!({"sessionId": "s"})),
        AdvertisedControls::default()
    );
    let advertised = advertised_controls(&json!({
        "sessionId": "s",
        "modes": {"currentModeId": "default", "availableModes": [{"id": "default"}, {"id": "yolo"}]},
        "configOptions": [
            {"id": "theme", "category": "ui", "options": [{"value": "dark"}]},
            {"id": "mode", "category": "mode", "options": [{"value": "plan"}, {"value": "act"}]}
        ],
        "models": {"availableModels": [{"modelId": "gem-2"}]}
    }));
    assert_eq!(advertised.modes, ["default", "yolo"]);
    assert_eq!(
        advertised.mode_option,
        Some((
            "mode".to_string(),
            vec!["plan".to_string(), "act".to_string()]
        ))
    );
    assert_eq!(advertised.models, ["gem-2"]);
}
