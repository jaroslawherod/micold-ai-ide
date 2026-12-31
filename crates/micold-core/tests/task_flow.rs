//! The flow of a task as the framework writes it (#3060, contracts/bundle.md, *Formats*): every format
//! that ever was is read, and only those. And what a refusal for it says.

use std::path::PathBuf;

use micold_core::coordination::task_flow::{
    digest, FrozenContent, PromptForm, TaskContext, TaskFlow, Unusable, BUNDLE_FORMAT,
    CONTEXT_FORMAT,
};
use micold_core::platform::client_api::flow_refusal::{FlowMistake, FlowRefusal, FlowUnread};
use serde_json::{json, Value};

fn example(format: u32, name: &str) -> String {
    let bundles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../flow/tests/bundles");
    let path = bundles.join(format.to_string()).join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn every_format_the_framework_ever_wrote_is_read_and_nothing_of_it_is_lost() {
    for format in 1..=BUNDLE_FORMAT {
        let text = example(format, "bundle.json");
        let flow = TaskFlow::read(&text).unwrap();
        assert_eq!(flow.format, format);
        assert_eq!(flow.worker_prompt.form, PromptForm::Addition);
        assert_eq!(flow.actions.len(), 13, "every action of either preset");
        assert_eq!(flow.actions[7].column, "implement");
        assert!(flow.actions[4].skipped.is_some(), "review-plan is skipped");
        let manifest = &flow.files["flow.json"];
        assert!(matches!(&manifest.content, FrozenContent::Text(t) if t.contains("write-plan")));
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(serde_json::to_value(&flow).unwrap(), value);

        let text = example(format, "context.json");
        let context = TaskContext::read(&text).unwrap();
        assert_eq!(context.labels, ["docs", "Bug"]);
        assert_eq!(context.issue.as_ref().unwrap().repository, "acme/shop");
        assert!(context.repositories[0].harness);
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(serde_json::to_value(&context).unwrap(), value);
    }
}

#[test]
fn a_newer_format_and_a_text_that_is_no_flow_are_refused() {
    let mut newer: Value = serde_json::from_str(&example(1, "bundle.json")).unwrap();
    newer["format"] = json!(BUNDLE_FORMAT + 1);
    newer["release"] = json!("9.0.0");
    let refused = TaskFlow::read(&newer.to_string()).unwrap_err();
    assert_eq!(
        refused,
        Unusable::Format {
            format: u64::from(BUNDLE_FORMAT + 1),
            reads: BUNDLE_FORMAT,
            release: Some("9.0.0".into())
        }
    );
    assert!(refused.to_string().contains("9.0.0"), "{refused}");
    for text in ["", "no", "{}", r#"{"format":0}"#, r#"{"format":1}"#] {
        assert!(TaskFlow::read(text).is_err(), "{text}");
        assert!(TaskContext::read(text).is_err(), "{text}");
    }
}

/// A preset with named flows: a bundle of format 2, facts that stay at format 1.
#[test]
fn a_bundle_of_format_2_keeps_its_flows_and_texts() {
    let mut named: Value = serde_json::from_str(&example(1, "bundle.json")).unwrap();
    named["format"] = json!(2);
    named["flows"] = json!(["bug", "design"]);
    named["given_up"] = json!({"design": "Say what is left."});
    let flow = TaskFlow::read(&named.to_string()).unwrap();
    assert_eq!(flow.flows, ["bug", "design"]);
    assert_eq!(
        flow.given_up.as_ref().unwrap()["design"],
        "Say what is left."
    );
    assert_eq!(serde_json::to_value(&flow).unwrap(), named);

    let mut facts: Value = serde_json::from_str(&example(1, "context.json")).unwrap();
    facts["format"] = json!(CONTEXT_FORMAT + 1);
    let refused = TaskContext::read(&facts.to_string()).unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("format 2, this release reads up to 1"),
        "{refused}"
    );
}

#[test]
fn a_file_outside_the_frozen_folder_is_refused() {
    let whole: Value = serde_json::from_str(&example(1, "bundle.json")).unwrap();
    for path in ["../x", "/x", "a/../../x", "a//x", "./x", "a\\x", ""] {
        let mut flow = whole.clone();
        flow["files"][path] = json!({"text": "x", "executable": false});
        let refused = TaskFlow::read(&flow.to_string()).unwrap_err();
        assert!(matches!(refused, Unusable::Malformed(_)), "{path}");
    }
    let mut flow = whole;
    flow["files"]["a/..b"] = json!({"base64": "/w==", "executable": true});
    TaskFlow::read(&flow.to_string()).unwrap();
}

#[test]
fn the_digest_is_of_both_texts() {
    // printf 'ab' | sha256sum
    let ab = "fb8e20fc2e4c3f248c60c39bd652f3c1347298bb977b8b4d5903b85055620603";
    assert_eq!(digest("a", "b"), ab);
    assert_ne!(digest("a", "c"), ab);
}

fn mistake(line: Option<u32>, place: Option<&str>, reason: &str) -> FlowMistake {
    FlowMistake {
        file: ".micold/flow/flow.toml".into(),
        line,
        place: place.map(str::to_owned),
        reason: reason.into(),
    }
}

#[test]
fn a_refusal_names_every_mistake_and_reads_back_as_it_was_written() {
    let mistakes = FlowRefusal::Mistakes {
        commit: "0a1b".into(),
        mistakes: vec![
            mistake(Some(7), Some("review"), "unknown action \"reviev\""),
            mistake(None, None, "is larger than 256 KiB"),
        ],
        more: 0,
    };
    assert_eq!(mistakes.code(), "flow_mistakes");
    let said = mistakes.message();
    for part in [
        "0a1b",
        "\n.micold/flow/flow.toml:7: unknown action \"reviev\"\n",
        "\n.micold/flow/flow.toml: is larger than 256 KiB",
    ] {
        assert!(said.contains(part), "{said}");
    }
    let written = serde_json::to_value(&mistakes).unwrap();
    assert_eq!(written["kind"], "mistakes");
    assert_eq!(written["mistakes"][0]["where"], "review");
    assert_eq!(written["mistakes"][1].get("line"), None);
    assert_eq!(written.get("more"), None);

    let reasons = [
        (FlowUnread::NotOnGithub, "not_on_github"),
        (FlowUnread::NoAnswer, "no_answer"),
        (FlowUnread::Refused, "refused"),
        (FlowUnread::NotFound, "not_found"),
        (FlowUnread::LabelsUnread, "labels_unread"),
        (FlowUnread::CheckFailed, "check_failed"),
        (FlowUnread::StillBeingRead, "still_being_read"),
    ];
    let unreadable = reasons.map(|(reason, text)| {
        let refused = FlowRefusal::Unreadable {
            reason,
            detail: "github.com/acme/shop did not answer".into(),
        };
        assert_eq!(refused.code(), "flow_unreadable");
        assert!(refused.message().contains("did not answer. A later start"));
        assert_eq!(serde_json::to_value(&refused).unwrap()["reason"], text);
        refused
    });
    let not_ready = FlowRefusal::NotReady {
        missing: vec!["what to do".into(), "when it is done".into()],
    };
    assert_eq!(
        not_ready.message(),
        "the issue is not ready: what to do; when it is done"
    );
    assert_eq!(
        serde_json::to_value(&not_ready).unwrap()["kind"],
        "not_ready"
    );
    for refused in unreadable.into_iter().chain([mistakes, not_ready]) {
        let text = serde_json::to_string(&refused).unwrap();
        assert_eq!(serde_json::from_str::<FlowRefusal>(&text).unwrap(), refused);
    }
}

/// A file may hold thousands of mistakes, and one may quote the file: what is kept has a limit and says
/// how many more there are.
#[test]
fn a_refusal_keeps_a_limited_part_of_very_many_mistakes() {
    let of = |all: Vec<FlowMistake>| {
        let refused = FlowRefusal::of_mistakes("0a1b".into(), all);
        let message = refused.message();
        let FlowRefusal::Mistakes { mistakes, more, .. } = refused else {
            panic!("{message}");
        };
        (mistakes, more, message)
    };
    let few = vec![mistake(Some(7), Some("review"), "unknown action"); 3];
    let (kept, more, message) = of(few.clone());
    assert_eq!((kept, more), (few, 0));
    assert!(message.ends_with("unknown action"), "{message}");

    let (kept, more, message) = of(vec![mistake(Some(1), None, "unknown key"); 5_000]);
    assert_eq!((kept.len(), more), (100, 4_900));
    assert!(message.contains("\nand 4900 more: "), "{message}");

    let long = "\u{fc}".repeat(100_000);
    let (kept, more, message) = of(vec![mistake(Some(1), Some(&long), &long); 100]);
    assert!(!kept.is_empty() && kept.len() + more as usize == 100);
    assert!(kept[0].reason.ends_with("\u{fc}\u{2026}"));
    assert!(message.len() < 40 * 1024, "{}", message.len());
}
