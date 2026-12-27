//! Feature 037: the state of a session's environment, and the sentences said about it.
//!
//! `SpawnEnv::classify` follows research R2's table. `explain` and `name_list` follow
//! contracts/reason-wording.md W1 and W2, and the rules W2a to W2f are asserted over every state
//! and both places.

use std::path::Path;

use micold_core::sessions::cli_reason::{
    explain, explain_one, name_list, AttemptDir, Explanation, Place, SpawnEnv, LABEL_ENABLED,
    LABEL_SCRIPT_PATH, LABEL_TIMEOUT,
};
use micold_core::sessions::session::AiCli;
use micold_core::workspaces::env_include::EnvIncludeOutcome;

const SCRIPT: &str = "/home/u/.bashrc";
const IMAGE: &str = "img:tag";
const PROJECT: &str = "/work/project";

const EVERY_STATE: [SpawnEnv; 6] = [
    SpawnEnv::IncludeOff,
    SpawnEnv::NoScriptPath,
    SpawnEnv::ScriptNotFound,
    SpawnEnv::ScriptFailed,
    SpawnEnv::ScriptTimedOut,
    SpawnEnv::Applied,
];
const BOTH_PLACES: [Place<'static>; 2] = [Place::ThisComputer, Place::Image(IMAGE)];

fn non_zero_exit() -> EnvIncludeOutcome {
    EnvIncludeOutcome::NonZeroExit {
        code: 3,
        diagnostic: "boom".to_string(),
    }
}

fn timed_out() -> EnvIncludeOutcome {
    EnvIncludeOutcome::TimedOut {
        diagnostic: "still running".to_string(),
    }
}

fn every_attempt() -> Vec<Option<EnvIncludeOutcome>> {
    vec![
        None,
        Some(EnvIncludeOutcome::Disabled),
        Some(EnvIncludeOutcome::Success),
        Some(EnvIncludeOutcome::MissingScript),
        Some(non_zero_exit()),
        Some(timed_out()),
    ]
}

fn told(missing: &[AiCli], env: SpawnEnv, place: Place<'_>, dir: AttemptDir<'_>) -> Explanation {
    explain(missing, env, place, dir).expect("a missing CLI has a reason")
}

/// The CLIs a client can be told about: Antigravity stays out until #2740 T027, so it is in no
/// sentence naming what is missing.
fn offered_clis() -> Vec<AiCli> {
    micold_core::sessions::provider::offered().collect()
}

// --- SpawnEnv::classify (research R2) ---

#[test]
fn include_off_is_the_state_whatever_the_path_and_the_attempt() {
    for path in ["", "   ", SCRIPT] {
        for attempt in every_attempt() {
            assert_eq!(
                SpawnEnv::classify(false, path, attempt.as_ref()),
                Some(SpawnEnv::IncludeOff),
                "`enabled` is tested first: with the switch off no script is sourced, so the \
                 path and an earlier attempt say nothing (path {path:?}, attempt {attempt:?})"
            );
        }
    }
}

#[test]
fn a_blank_script_path_is_its_own_state_whatever_the_attempt() {
    for path in ["", "   "] {
        for attempt in every_attempt() {
            assert_eq!(
                SpawnEnv::classify(true, path, attempt.as_ref()),
                Some(SpawnEnv::NoScriptPath),
                "a blank path is tested before the attempt: nothing is sourced, and the action \
                 is to set the path, not to turn the switch on (path {path:?})"
            );
        }
    }
}

#[test]
fn a_missing_script_is_script_not_found() {
    assert_eq!(
        SpawnEnv::classify(true, SCRIPT, Some(&EnvIncludeOutcome::MissingScript)),
        Some(SpawnEnv::ScriptNotFound),
        "the resolver found no file at the script path"
    );
}

#[test]
fn a_non_zero_exit_is_script_failed() {
    assert_eq!(
        SpawnEnv::classify(true, SCRIPT, Some(&non_zero_exit())),
        Some(SpawnEnv::ScriptFailed),
        "the script was sourced and exited with an error"
    );
}

#[test]
fn a_timeout_is_script_timed_out() {
    assert_eq!(
        SpawnEnv::classify(true, SCRIPT, Some(&timed_out())),
        Some(SpawnEnv::ScriptTimedOut),
        "the script ran past the timeout"
    );
}

#[test]
fn a_successful_attempt_is_applied() {
    assert_eq!(
        SpawnEnv::classify(true, SCRIPT, Some(&EnvIncludeOutcome::Success)),
        Some(SpawnEnv::Applied),
        "the script's PATH additions reached the session"
    );
}

#[test]
fn settings_that_call_for_an_attempt_with_none_known_have_no_state() {
    for attempt in [None, Some(EnvIncludeOutcome::Disabled)] {
        assert_eq!(
            SpawnEnv::classify(true, SCRIPT, attempt.as_ref()),
            None,
            "on with a path set, the state is the attempt's outcome, and a guess would name a \
             cause that may not hold (attempt {attempt:?})"
        );
    }
}

#[test]
fn only_applied_counts_as_the_script_applied() {
    for env in EVERY_STATE {
        assert_eq!(
            env.script_applied(),
            env == SpawnEnv::Applied,
            "FR-002 lets a sentence say the CLI is not there only when the script's PATH \
             additions reached the session ({env:?})"
        );
    }
}

// --- name_list (W1) ---

#[test]
fn a_name_list_reads_as_prose() {
    assert_eq!(name_list(&[]), None, "nothing to name");
    assert_eq!(
        name_list(&[AiCli::Pi]).as_deref(),
        Some("Pi Coding Agent"),
        "name_list of one CLI [Pi]"
    );
    assert_eq!(
        name_list(&[AiCli::ClaudeCode, AiCli::Copilot]).as_deref(),
        Some("Claude Code and GitHub Copilot"),
        "name_list of two CLIs [Claude Code, Copilot]"
    );
    assert_eq!(
        name_list(&[AiCli::ClaudeCode, AiCli::Copilot, AiCli::Pi]).as_deref(),
        Some("Claude Code, GitHub Copilot and Pi Coding Agent"),
        "the last two are joined by \"and\", with no comma before it"
    );
}

// --- explain (W2) ---

#[test]
fn nothing_missing_has_no_explanation() {
    for env in EVERY_STATE {
        for place in BOTH_PLACES {
            assert_eq!(
                explain(&[], env, place, AttemptDir::Home),
                None,
                "with every CLI found there is nothing to say ({env:?}, {place:?})"
            );
        }
    }
}

#[test]
fn include_off_on_this_computer() {
    let said = told(
        &[AiCli::Pi],
        SpawnEnv::IncludeOff,
        Place::ThisComputer,
        AttemptDir::Home,
    );
    assert_eq!(
        said.reason,
        "A session would not find Pi Coding Agent: sessions get only the login PATH, because \
         \"Source a script before each session\" is off.",
        "reason: IncludeOff on this computer, CLI set [Pi Coding Agent]"
    );
    assert_eq!(
        said.action,
        "Turn it on if your startup file puts it on the PATH, or install it on the login PATH.",
        "action: IncludeOff on this computer, CLI set [Pi Coding Agent]"
    );
}

#[test]
fn include_off_in_an_image() {
    let said = told(
        &[AiCli::Pi],
        SpawnEnv::IncludeOff,
        Place::Image(IMAGE),
        AttemptDir::Home,
    );
    assert_eq!(
        said.reason,
        "A session in img:tag would not find Pi Coding Agent: sessions get only the image's \
         PATH, because \"Source a script before each session\" is off.",
        "reason: IncludeOff in an image, CLI set [Pi Coding Agent]"
    );
    assert_eq!(
        said.action,
        "Turn it on if your startup file puts it on the PATH, or use an image that puts it on \
         its PATH.",
        "action: IncludeOff in an image, CLI set [Pi Coding Agent]"
    );
}

#[test]
fn no_script_path_on_this_computer() {
    let said = told(
        &[AiCli::Pi],
        SpawnEnv::NoScriptPath,
        Place::ThisComputer,
        AttemptDir::Home,
    );
    assert_eq!(
        said.reason,
        "A session would not find Pi Coding Agent: no script is sourced, because \"Script \
         path\" is empty.",
        "reason: NoScriptPath on this computer, CLI set [Pi Coding Agent]"
    );
    assert_eq!(
        said.action,
        "Set \"Script path\" if a startup file puts it on the PATH, or install it on the login \
         PATH.",
        "action: NoScriptPath on this computer, CLI set [Pi Coding Agent]"
    );
}

#[test]
fn no_script_path_in_an_image() {
    let said = told(
        &[AiCli::Pi],
        SpawnEnv::NoScriptPath,
        Place::Image(IMAGE),
        AttemptDir::Home,
    );
    assert_eq!(
        said.reason,
        "A session in img:tag would not find Pi Coding Agent: no script is sourced, because \
         \"Script path\" is empty.",
        "reason: NoScriptPath in an image, CLI set [Pi Coding Agent]"
    );
    assert_eq!(
        said.action,
        "Set \"Script path\" if a startup file puts it on the PATH, or use an image that puts \
         it on its PATH.",
        "action: NoScriptPath in an image, CLI set [Pi Coding Agent]"
    );
}

#[test]
fn script_not_found_names_the_directory_and_the_field() {
    let said = told(
        &[AiCli::Pi],
        SpawnEnv::ScriptNotFound,
        Place::ThisComputer,
        AttemptDir::Home,
    );
    assert_eq!(
        said.reason,
        "A session would not find Pi Coding Agent: the startup script was not found for your \
         home directory, so its PATH additions are not applied.",
        "reason: ScriptNotFound on this computer, CLI set [Pi Coding Agent]"
    );
    assert_eq!(
        said.action, "Correct \"Script path\".",
        "action: ScriptNotFound on this computer, CLI set [Pi Coding Agent]"
    );

    let in_image = told(
        &[AiCli::Pi],
        SpawnEnv::ScriptNotFound,
        Place::Image(IMAGE),
        AttemptDir::Home,
    );
    assert_eq!(
        in_image.reason,
        "A session in img:tag would not find Pi Coding Agent: the startup script was not found \
         for your home directory, so its PATH additions are not applied.",
        "reason: ScriptNotFound in an image, CLI set [Pi Coding Agent]"
    );
    assert_eq!(in_image.action, said.action, "action in an image matches the one on this computer: ScriptNotFound, CLI set [Pi Coding Agent]");
}

#[test]
fn script_failed_names_the_directory_and_the_field() {
    let said = told(
        &[AiCli::Pi],
        SpawnEnv::ScriptFailed,
        Place::ThisComputer,
        AttemptDir::Home,
    );
    assert_eq!(
        said.reason,
        "A session would not find Pi Coding Agent: the startup script exited with an error for \
         your home directory, so its PATH additions are not applied.",
        "reason: ScriptFailed on this computer, CLI set [Pi Coding Agent]"
    );
    assert_eq!(
        said.action, "Fix the script named in \"Script path\".",
        "action: ScriptFailed on this computer, CLI set [Pi Coding Agent]"
    );

    let in_image = told(
        &[AiCli::Pi],
        SpawnEnv::ScriptFailed,
        Place::Image(IMAGE),
        AttemptDir::Home,
    );
    assert_eq!(
        in_image.reason,
        "A session in img:tag would not find Pi Coding Agent: the startup script exited with \
         an error for your home directory, so its PATH additions are not applied.",
        "reason: ScriptFailed in an image, CLI set [Pi Coding Agent]"
    );
    assert_eq!(in_image.action, said.action, "action in an image matches the one on this computer: ScriptFailed, CLI set [Pi Coding Agent]");
}

#[test]
fn script_timed_out_names_the_directory_and_both_fields() {
    let said = told(
        &[AiCli::Pi],
        SpawnEnv::ScriptTimedOut,
        Place::ThisComputer,
        AttemptDir::Home,
    );
    assert_eq!(
        said.reason,
        "A session would not find Pi Coding Agent: the startup script timed out for your home \
         directory, so its PATH additions are not applied.",
        "reason: ScriptTimedOut on this computer, CLI set [Pi Coding Agent]"
    );
    assert_eq!(
        said.action, "Fix the script named in \"Script path\", or raise \"Timeout\".",
        "action: ScriptTimedOut on this computer, CLI set [Pi Coding Agent]"
    );

    let in_image = told(
        &[AiCli::Pi],
        SpawnEnv::ScriptTimedOut,
        Place::Image(IMAGE),
        AttemptDir::Home,
    );
    assert_eq!(
        in_image.reason,
        "A session in img:tag would not find Pi Coding Agent: the startup script timed out for \
         your home directory, so its PATH additions are not applied.",
        "reason: ScriptTimedOut in an image, CLI set [Pi Coding Agent]"
    );
    assert_eq!(in_image.action, said.action, "action in an image matches the one on this computer: ScriptTimedOut, CLI set [Pi Coding Agent]");
}

#[test]
fn applied_on_this_computer_names_both_ways_out() {
    let said = told(
        &[AiCli::Pi],
        SpawnEnv::Applied,
        Place::ThisComputer,
        AttemptDir::Home,
    );
    assert_eq!(
        said.reason,
        "Pi Coding Agent was not found on the PATH sessions get for your home directory: the \
         login PATH plus what the startup script adds.",
        "reason: Applied on this computer, CLI set [Pi Coding Agent]"
    );
    assert_eq!(
        said.action, "Install it, or make the script add its directory.",
        "action: Applied on this computer, CLI set [Pi Coding Agent]"
    );
}

#[test]
fn applied_in_an_image_keeps_the_sentence_of_027() {
    // W2d: reason and action joined by a space are the sentence `missing_cli_notice` wrote before
    // this feature, byte for byte.
    let one = told(
        &[AiCli::Copilot],
        SpawnEnv::Applied,
        Place::Image(IMAGE),
        AttemptDir::Home,
    );
    assert_eq!(
        format!("{} {}", one.reason, one.action),
        "GitHub Copilot isn't in img:tag. Sessions run in that image, so it has to provide any \
         AI CLI you want to use.",
        "Applied in an image, CLI set [Copilot]: reason and action joined are the 027 sentence"
    );
    let all = told(
        &offered_clis(),
        SpawnEnv::Applied,
        Place::Image(IMAGE),
        AttemptDir::Dir(Path::new(PROJECT)),
    );
    assert_eq!(
        format!("{} {}", all.reason, all.action),
        "Claude Code, GitHub Copilot, Pi Coding Agent, Codex and OpenCode aren't in img:tag. Sessions run in \
         that image, so it has to provide any AI CLI you want to use.",
        "Applied in an image, CLI set [all three]: reason and action joined are the 027 sentence"
    );
}

#[test]
fn several_clis_are_them_and_were() {
    let two = [AiCli::Copilot, AiCli::Pi];
    let off = told(
        &two,
        SpawnEnv::IncludeOff,
        Place::ThisComputer,
        AttemptDir::Home,
    );
    assert_eq!(
        off.reason,
        "A session would not find GitHub Copilot and Pi Coding Agent: sessions get only the \
         login PATH, because \"Source a script before each session\" is off.",
        "reason: IncludeOff on this computer, CLI set [Copilot, Pi]"
    );
    assert_eq!(
        off.action,
        "Turn it on if your startup file puts them on the PATH, or install them on the login \
         PATH.",
        "\"Turn it on\" is the switch. \"them\" is the CLIs"
    );
    let in_image = told(
        &two,
        SpawnEnv::NoScriptPath,
        Place::Image(IMAGE),
        AttemptDir::Home,
    );
    assert_eq!(
        in_image.action,
        "Set \"Script path\" if a startup file puts them on the PATH, or use an image that \
         puts them on its PATH.",
        "action: NoScriptPath in an image, CLI set [Copilot, Pi]"
    );

    let applied = told(
        &two,
        SpawnEnv::Applied,
        Place::ThisComputer,
        AttemptDir::Home,
    );
    assert_eq!(
        applied.reason,
        "GitHub Copilot and Pi Coding Agent were not found on the PATH sessions get for your \
         home directory: the login PATH plus what the startup script adds.",
        "reason: Applied on this computer, CLI set [Copilot, Pi]"
    );
    assert_eq!(
        applied.action, "Install them, or make the script add their directories.",
        "action: Applied on this computer, CLI set [Copilot, Pi]"
    );

    let three = told(
        &offered_clis(),
        SpawnEnv::Applied,
        Place::ThisComputer,
        AttemptDir::Home,
    );
    assert!(
        three.reason.starts_with(
            "Claude Code, GitHub Copilot, Pi Coding Agent, Codex and OpenCode were not found"
        ),
        "three names, plural verb: {}",
        three.reason
    );
}

#[test]
fn a_row_s_own_directory_is_named_as_displayed() {
    let dir = AttemptDir::Dir(Path::new(PROJECT));
    let timed_out = told(
        &[AiCli::Pi],
        SpawnEnv::ScriptTimedOut,
        Place::ThisComputer,
        dir,
    );
    assert_eq!(
        timed_out.reason,
        "A session would not find Pi Coding Agent: the startup script timed out for \
         /work/project, so its PATH additions are not applied.",
        "ScriptTimedOut on this computer in a row's own directory, CLI set [Pi]: reason"
    );
    let applied = told(&[AiCli::Pi], SpawnEnv::Applied, Place::ThisComputer, dir);
    assert_eq!(
        applied.reason,
        "Pi Coding Agent was not found on the PATH sessions get for /work/project: the login \
         PATH plus what the startup script adds.",
        "Applied on this computer in a row's own directory, CLI set [Pi]: reason"
    );
}

// --- The rules of W2, over every state and both places ---

/// Every `(state, place, explanation)` for one, two and three missing CLIs, with the attempt made
/// for `dir`.
fn every_explanation(dir: AttemptDir<'_>) -> Vec<(SpawnEnv, Place<'static>, Explanation)> {
    let mut all = Vec::new();
    for env in EVERY_STATE {
        for place in BOTH_PLACES {
            for missing in [&AiCli::ALL[..1], &AiCli::ALL[..2], &AiCli::ALL[..]] {
                all.push((env, place, told(missing, env, place, dir)));
            }
        }
    }
    all
}

#[test]
fn w2a_no_sentence_says_not_installed_unless_the_script_was_applied() {
    for (env, place, said) in every_explanation(AttemptDir::Home) {
        if env.script_applied() {
            continue;
        }
        for sentence in [&said.reason, &said.action] {
            for claim in ["isn't installed", "not installed", "isn't in", "aren't in"] {
                assert!(
                    !sentence.contains(claim),
                    "FR-002: without the script applied nobody knows the CLI is absent, so \
                     \"{claim}\" is a guess ({env:?}, {place:?}): {sentence}"
                );
            }
        }
        let lowered = said.action.to_lowercase();
        assert!(
            !(lowered.starts_with("install") || lowered.starts_with("use an image")),
            "SC-003: installing is never the only action while the script is not applied \
             ({env:?}, {place:?}): {}",
            said.action
        );
        assert!(
            said.action.contains(LABEL_SCRIPT_PATH) || said.action.starts_with("Turn it on"),
            "the action names an environment-include setting ({env:?}, {place:?}): {}",
            said.action
        );
    }
}

#[test]
fn w2b_every_quoted_label_is_one_the_settings_page_shows() {
    let labels = [LABEL_ENABLED, LABEL_SCRIPT_PATH, LABEL_TIMEOUT];
    assert_eq!(
        labels,
        [
            "Source a script before each session",
            "Script path",
            "Timeout"
        ],
        "the labels the Settings page renders"
    );
    for (env, place, said) in every_explanation(AttemptDir::Home) {
        for sentence in [&said.reason, &said.action] {
            // Odd-numbered pieces of a split on `"` are what sits between a pair of quotes.
            let quoted: Vec<&str> = sentence.split('"').skip(1).step_by(2).collect();
            for label in quoted {
                assert!(
                    labels.contains(&label),
                    "FR-003: \"{label}\" is not a label on the page ({env:?}, {place:?}): \
                     {sentence}"
                );
            }
        }
    }
}

#[test]
fn w2c_the_directory_is_named_exactly_where_an_attempt_is_reported() {
    for (dir, shown) in [
        (AttemptDir::Home, "your home directory"),
        (AttemptDir::Dir(Path::new(PROJECT)), PROJECT),
    ] {
        for (env, place, said) in every_explanation(dir) {
            let reports_an_attempt = !matches!(
                (env, place),
                (SpawnEnv::IncludeOff | SpawnEnv::NoScriptPath, _)
                    | (SpawnEnv::Applied, Place::Image(_))
            );
            let both = format!("{} {}", said.reason, said.action);
            assert_eq!(
                both.contains(shown),
                reports_an_attempt,
                "FR-004a: a reason that reports an attempt says which directory it was for, \
                 and a settings state names none ({env:?}, {place:?}): {both}"
            );
        }
    }
}

#[test]
fn w2e_no_sentence_names_a_platform_s_startup_file() {
    for (env, place, said) in every_explanation(AttemptDir::Home) {
        for sentence in [&said.reason, &said.action] {
            for file in [".bashrc", ".zshrc", ".profile", "$PROFILE"] {
                assert!(
                    !sentence.contains(file),
                    "FR-016: \"the startup script\" is the stored script path on every platform \
                     ({env:?}, {place:?}): {sentence}"
                );
            }
        }
    }
}

#[test]
fn w2f_no_sentence_sends_the_user_to_another_line() {
    for (env, place, said) in every_explanation(AttemptDir::Home) {
        for sentence in [&said.reason, &said.action] {
            assert!(
                !sentence.to_lowercase().contains("see below"),
                "FR-007: the note is complete by itself ({env:?}, {place:?}): {sentence}"
            );
        }
    }
}

// --- W3: the sentence said when a start is refused ---

use micold_core::sessions::cli_reason::{
    start_refusal, start_refusal_not_installed, start_refusal_unknown,
};
use micold_core::sessions::terminal::LaunchMode;

const BOTH_LAUNCHES: [LaunchMode; 2] = [LaunchMode::Fresh, LaunchMode::Resume];
const FAILED_ATTEMPTS: [SpawnEnv; 3] = [
    SpawnEnv::ScriptNotFound,
    SpawnEnv::ScriptFailed,
    SpawnEnv::ScriptTimedOut,
];

fn applied_in_an_image(env: SpawnEnv, place: Place<'_>) -> bool {
    env == SpawnEnv::Applied && place != Place::ThisComputer
}

/// Every `(cli, state, place)` W3's first row covers: all but `Applied` in an image.
fn every_refusal_that_follows_explain() -> Vec<(AiCli, SpawnEnv, Place<'static>)> {
    let mut all = Vec::new();
    for cli in AiCli::ALL {
        for env in EVERY_STATE {
            for place in BOTH_PLACES {
                if !applied_in_an_image(env, place) {
                    all.push((cli, env, place));
                }
            }
        }
    }
    all
}

fn project() -> AttemptDir<'static> {
    AttemptDir::Dir(Path::new(PROJECT))
}

#[test]
fn a_fresh_refusal_is_the_explanation_and_the_offer_of_another_cli() {
    for (cli, env, place) in every_refusal_that_follows_explain() {
        let Explanation { reason, action } = told(&[cli], env, place, project());
        assert_eq!(
            start_refusal(cli, env, place, project(), LaunchMode::Fresh),
            format!("{reason} {action} Or start this session on another AI CLI."),
            "W3 ({cli:?}, {env:?}, {place:?})"
        );
    }
}

#[test]
fn a_resume_refusal_is_the_explanation_and_says_to_restart_this_session() {
    for (cli, env, place) in every_refusal_that_follows_explain() {
        let Explanation { reason, action } = told(&[cli], env, place, project());
        assert_eq!(
            start_refusal(cli, env, place, project(), LaunchMode::Resume),
            format!(
                "{reason} {action} Then restart this session: its conversation can only continue \
                 in {cli}."
            ),
            "W3 ({cli:?}, {env:?}, {place:?})"
        );
    }
}

#[test]
fn w3b_applied_in_an_image_keeps_the_refusal_of_027() {
    for cli in AiCli::ALL {
        assert_eq!(
            start_refusal(
                cli,
                SpawnEnv::Applied,
                Place::Image(IMAGE),
                project(),
                LaunchMode::Fresh
            ),
            format!(
                "{cli} isn't in {IMAGE}, where sessions run. Choose an image that provides it, or \
                 start this session on another AI CLI."
            ),
            "W3b: Applied in an image, fresh launch, refusal for {cli:?}"
        );
        assert_eq!(
            start_refusal(
                cli,
                SpawnEnv::Applied,
                Place::Image(IMAGE),
                project(),
                LaunchMode::Resume
            ),
            format!(
                "{cli} isn't in {IMAGE}, where sessions run, and this conversation can only \
                 continue in it. Choose an image that provides it, then restart this session."
            ),
            "W3b: Applied in an image, resume launch, refusal for {cli:?}"
        );
    }
}

#[test]
fn w3a_a_resume_refusal_never_offers_another_cli() {
    for cli in AiCli::ALL {
        for env in EVERY_STATE {
            for place in BOTH_PLACES {
                let said = start_refusal(cli, env, place, project(), LaunchMode::Resume);
                assert!(
                    said.contains("restart this session"),
                    "a resume says to restart this session ({env:?}, {place:?}): {said}"
                );
                assert!(
                    !said.contains("another AI CLI"),
                    "FR-009: a conversation continues only in its own CLI ({env:?}, {place:?}): \
                     {said}"
                );
            }
        }
    }
}

#[test]
fn w3c_a_failed_attempt_never_says_to_install() {
    for cli in AiCli::ALL {
        for place in BOTH_PLACES {
            for launch in BOTH_LAUNCHES {
                for env in FAILED_ATTEMPTS {
                    let said = start_refusal(cli, env, place, project(), launch);
                    assert!(!said.is_empty(), "something is said ({env:?}, {place:?})");
                    assert!(
                        !said.to_lowercase().contains("install"),
                        "FR-009: the script is the cause ({env:?}, {place:?}, {launch:?}): {said}"
                    );
                }
                for env in [SpawnEnv::IncludeOff, SpawnEnv::NoScriptPath] {
                    let said = start_refusal(cli, env, place, project(), launch);
                    assert!(
                        said.contains("Turn it on") || said.contains(LABEL_SCRIPT_PATH),
                        "SC-003: installing is never the only action ({env:?}, {place:?}, \
                         {launch:?}): {said}"
                    );
                }
            }
        }
    }
}

#[test]
fn w3d_both_forms_begin_with_the_explanation() {
    for (cli, env, place) in every_refusal_that_follows_explain() {
        let Explanation { reason, action } = told(&[cli], env, place, AttemptDir::Home);
        for launch in BOTH_LAUNCHES {
            let said = start_refusal(cli, env, place, AttemptDir::Home, launch);
            assert!(
                said.starts_with(&format!("{reason} {action} ")),
                "FR-012: one reason on every surface ({env:?}, {place:?}, {launch:?}): {said}"
            );
        }
    }
}

#[test]
fn a_refusal_with_no_known_state_claims_nothing_about_the_cause() {
    for cli in AiCli::ALL {
        assert_eq!(
            start_refusal_unknown(cli),
            format!(
                "{cli} would not be found by a session here. Start this session on another AI CLI."
            ),
            "refusal with no known state for {cli:?}"
        );
    }
}

#[test]
fn w3e_no_refusal_says_not_installed_unless_the_script_was_applied() {
    let mut said = Vec::new();
    for cli in AiCli::ALL {
        said.push(start_refusal_unknown(cli));
        for env in EVERY_STATE {
            if env.script_applied() {
                continue;
            }
            for place in BOTH_PLACES {
                for launch in BOTH_LAUNCHES {
                    said.push(start_refusal(cli, env, place, project(), launch));
                }
            }
        }
    }
    for sentence in said {
        assert!(!sentence.is_empty(), "something is said");
        for claim in ["isn't installed", "not installed", "isn't in", "aren't in"] {
            assert!(
                !sentence.contains(claim),
                "FR-002: without the script applied \"{claim}\" is a guess: {sentence}"
            );
        }
        let lowered = sentence.to_lowercase();
        assert!(
            !(lowered.starts_with("install") || lowered.starts_with("use an image")),
            "SC-003: installing is never the only action: {sentence}"
        );
    }
}

/// 037 M2 review F4: `explain_one` is `explain` for a list of one, in every state and place and
/// for both kinds of directory. It exists so a caller with one CLI has no empty case to handle.
#[test]
fn explain_one_says_what_explain_says_for_a_list_of_one() {
    for cli in AiCli::ALL {
        for env in EVERY_STATE {
            for place in BOTH_PLACES {
                for dir in [AttemptDir::Home, AttemptDir::Dir(Path::new(PROJECT))] {
                    assert_eq!(
                        Some(explain_one(cli, env, place, dir)),
                        explain(&[cli], env, place, dir),
                        "{cli}, {env:?}, {place:?}, {dir:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_cli_absent_from_the_services_own_path_is_not_installed_not_a_missing_script() {
    let fresh =
        start_refusal_not_installed(AiCli::ClaudeCode, Place::Image(IMAGE), LaunchMode::Fresh);
    assert_eq!(
        fresh,
        "Claude Code is not installed in the image img:tag, where sessions run. Use an image that \
         provides it, or start this session on another AI CLI."
    );
    let resume =
        start_refusal_not_installed(AiCli::ClaudeCode, Place::Image(IMAGE), LaunchMode::Resume);
    assert!(
        resume.contains("is not installed in the image img:tag"),
        "{resume}"
    );
    assert!(resume.contains("restart this session"), "{resume}");
    let host =
        start_refusal_not_installed(AiCli::ClaudeCode, Place::ThisComputer, LaunchMode::Fresh);
    assert!(host.starts_with("Claude Code is not installed"), "{host}");
    for said in [fresh, resume, host] {
        assert!(
            !said.contains("startup script"),
            "no script is blamed: {said}"
        );
    }
    // The existing wording stays for the case the script might have supplied the CLI.
    let kept = start_refusal(
        AiCli::ClaudeCode,
        SpawnEnv::ScriptNotFound,
        Place::Image(IMAGE),
        project(),
        LaunchMode::Fresh,
    );
    assert!(kept.contains("the startup script was not found"), "{kept}");
}
