//! #2198: the issue body rides `GithubIssue.body` and `RenderPromptTemplate.issue_body`, both
//! additive (omitted when empty or absent), and no `Debug` line prints it (038 FR-025).
use micold_core::platform::client_api::messages::{GithubIssue, RequestBody};
use serde_json::json;

#[test]
fn the_body_roundtrips_and_is_omitted_when_empty() {
    let issue = GithubIssue {
        number: 42,
        title: "Crash".into(),
        labels: vec![],
        updated_at: "t".into(),
        author: "octo".into(),
        body: "It crashes".into(),
    };
    let wire = serde_json::to_value(&issue).unwrap();
    assert_eq!(wire["body"], "It crashes");
    assert_eq!(serde_json::from_value::<GithubIssue>(wire).unwrap(), issue);
    let bare = GithubIssue {
        body: String::new(),
        ..issue.clone()
    };
    assert!(serde_json::to_value(&bare).unwrap().get("body").is_none());
    let old = json!({"number":1,"title":"a","labels":[],"updated_at":"t","author":"o"});
    assert_eq!(serde_json::from_value::<GithubIssue>(old).unwrap().body, "");
    assert!(!format!("{issue:?}").contains("It crashes"));
}

#[test]
fn the_render_request_carries_issue_body_only_when_held() {
    let ask = json!({"type":"render_prompt_template","daemon":"d1","project":"p","location":"l",
        "issue_title":"T","issue_body":"B"});
    let RequestBody::RenderPromptTemplate { issue_body, .. } = serde_json::from_value(ask).unwrap()
    else {
        panic!("not a render request");
    };
    assert_eq!(issue_body.as_deref(), Some("B"));
    let none = json!({"type":"render_prompt_template","daemon":"d1","project":"p","location":"l"});
    let RequestBody::RenderPromptTemplate { issue_body, .. } =
        serde_json::from_value(none).unwrap()
    else {
        panic!("not a render request");
    };
    assert_eq!(issue_body, None);
}
