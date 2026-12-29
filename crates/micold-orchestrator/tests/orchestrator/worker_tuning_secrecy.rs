//! A secret that the orchestrator knows is in nothing that it says or keeps of a worker's settings (#2996
//! T078, SC-007), wherever it came in: in a reason, in the user's note or in what the worker wrote.

use super::worker_tuning_changes::settings;
use super::worker_tuning_proposals::{decline, memory, question, roomy, text};
use super::worker_tuning_write::listed_changes;
use super::*;

/// The token of the project.
const SECRET: &str = "fake-good-known2996secret";

fn holds(bytes: &[u8]) -> bool {
    bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_known_secret_is_in_no_diagnostics_message_proposal_audit_entry_or_log() {
    let log = crate::mcp::log();
    let (stand, office) = Stand::start().await.furnished_over(&[(A, SECRET)]).await;
    stand.templates.put(TEMPLATE, roomy());
    // The worker says it in its turn.
    let turn = std::fs::read_to_string(crate::structured::fixture("text-turn.jsonl")).unwrap();
    let said = turn.replace("clear daytime sky", SECRET);
    assert!(holds(said.as_bytes()));
    let played = stand.dir().join("turn-with-a-secret.jsonl");
    std::fs::write(&played, said).unwrap();
    let script = format!("on-message {}\n", played.display());
    stand.listener.seed("acme/a", &script);
    let (row, _) = stand.at_work(&office).await;
    let now = stand.now();
    stand.ran_out("e1", now).await;
    let killed = super::resize::after(
        super::resize::up(super::resize::FIRST, "6Gi"),
        super::resize::KILLED,
        1,
        now,
    );
    stand.says(&row, killed);
    until("it is told", async || {
        let told = stand.told(&office).await;
        told.iter().any(|(event, _)| event == "worker_failed")
    })
    .await;

    // A script or a variable that holds it is refused, not stored without it.
    let script = format!("fetch {SECRET}");
    for (setting, value) in [("startup_script", script.as_str()), ("env:CACHE", SECRET)] {
        let refused = stand.call(&office, "propose_worker_setting", text(setting, value));
        let refused = refused.await.unwrap_err();
        assert_eq!(refused.code, "secret_refused", "{setting}");
        assert!(!refused.message.contains(SECRET));
    }

    // One proposal is declined with a note, one is confirmed.
    let mut ws = stand.api.client().await;
    let with_reason = |value: &str| {
        let mut args = memory(value, &["e1"]);
        args["reason"] = json!(format!("the clone with {SECRET} ran out"));
        args
    };
    let declined = stand.proposed(&office, with_reason("8Gi")).await;
    let shown = question(&mut ws, &declined).await;
    let note = format!("not with {SECRET}");
    let done = decline(&mut ws, &declined, Some(&note)).await;
    assert_eq!(done["outcome"], json!({"outcome": "declined"}), "{done}");
    let of_model = json!({"project": A, "setting": "model", "value": "opus",
        "reason": format!("{SECRET} needs it")});
    let confirmed = stand.confirmed(&office, &mut ws, of_model).await;

    let proposal = question(&mut ws, &confirmed).await;
    let listed = json!({ "project": A });
    let said = [
        (
            "the diagnostics",
            stand.diagnostics(&office, &row.unit).await,
        ),
        ("an open proposal", shown),
        ("a confirmed proposal", proposal),
        ("the user's settings", settings(&mut ws, None).await),
        ("the changes", json!(listed_changes(&mut ws).await)),
        (
            "the coordinator's settings",
            stand
                .call(&office, "list_worker_settings", listed)
                .await
                .unwrap(),
        ),
        (
            "the inbox",
            stand.call(&office, "read_inbox", json!({})).await.unwrap(),
        ),
        ("the messages", json!(stand.told(&office).await)),
        ("the audit log", json!(stand.audited_settings().await)),
    ];
    for (what, said) in &said {
        let said = said.to_string();
        assert!(!said.contains(SECRET), "in {what}: {said}");
    }
    let all = said.iter().map(|(_, said)| said.to_string());
    let masked = all.filter(|said| said.contains("****")).count();
    assert!(masked >= 5, "the reasons and the note are still there");

    // Nothing that is kept has it but the file of the tokens, and what the worker itself wrote.
    let kept: Vec<_> = crate::ws_upstreams::walk(stand.dir())
        .into_iter()
        .filter(|file| *file != played && holds(&std::fs::read(file).unwrap_or_default()))
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(kept[0].to_string_lossy().contains("github-tokens"));
    let logged = String::from_utf8_lossy(&log.lock().unwrap()).into_owned();
    assert!(logged.contains(" micold_orchestrator"), "it logs");
    let ours = |line: &&str| line.contains(" micold_") && line.contains(SECRET);
    assert_eq!(logged.lines().find(ours), None);
}
