//! Every `settings.json` example in a settings contract loads as written (006 BUG-009).
//!
//! The contracts are where a user or a later feature copies a settings document from. Feature 006's
//! showed `"theme": "FollowSystem"` and feature 027's `"theme": "System"`, but `ThemePreference`
//! serializes snake_case, so neither parsed: a `settings.json` written from either example was
//! moved to `settings.json.bak` and every setting in it was replaced by the defaults. Nothing
//! failed, because nothing read the examples.
//!
//! This loads each example through the real [`JsonFileSettingsStore`], so an example stays a
//! document the app accepts. The contracts it reads are therefore test inputs rather than
//! documentation, and `.gitattributes` says so (`-micold-docs`), as it does for the other specs a
//! test reads — otherwise an edit to an example would skip the suite that checks it.

use std::fs;
use std::path::{Path, PathBuf};

use micold_core::platform::settings::{JsonFileSettingsStore, SettingsStore};
use micold_core::platform::theme::ThemePreference;
use micold_core::workspaces::store::LoadStatus;
use serde_json::Value;

/// The contracts that show an on-disk `settings.json`. Named rather than globbed, for the same
/// reason the `.gitattributes` carve-outs are: each one is a file this test makes a test input.
const CONTRACTS: &[&str] = &[
    "specs/003-material-design-layout/contracts/settings-schema.md",
    "specs/006-real-terminal-emulator/contracts/settings-schema.md",
    "specs/027-sandboxed-daemon-runtime/contracts/sandbox-settings-schema.md",
];

fn repo_root() -> PathBuf {
    // tests/ -> micold-core/ -> crates/ -> repo root
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The body of every JSON fence (```` ```json ````, ```` ```jsonc ````, with or without an info
/// string) that holds a settings document, recognised by its `settings_version` key. A fence left
/// open at the end of the file is returned too, so the load reports it rather than the scan
/// dropping it.
fn settings_examples(markdown: &str) -> Vec<String> {
    let mut examples = Vec::new();
    let mut current: Option<String> = None;
    for line in markdown.lines() {
        let fence = line.trim().to_ascii_lowercase();
        match current.as_mut() {
            None if fence.starts_with("```json") => current = Some(String::new()),
            None => {}
            Some(_) if fence.starts_with("```") => examples.extend(current.take()),
            Some(body) => {
                body.push_str(strip_line_comment(line));
                body.push('\n');
            }
        }
    }
    examples.extend(current);
    examples.retain(|body| body.contains("\"settings_version\""));
    examples
}

/// Where `example` and `stored` disagree: every value the example sets must be stored as written.
/// Objects are compared key by key, so a field the example leaves out may take any default.
fn differences(path: &str, example: &Value, stored: &Value, out: &mut Vec<String>) {
    match (example, stored) {
        (Value::Object(example), Value::Object(stored)) => {
            for (key, value) in example {
                let at = format!("{path}.{key}");
                match stored.get(key) {
                    Some(kept) => differences(&at, value, kept, out),
                    None => out.push(format!("{at} is not a field the app keeps")),
                }
            }
        }
        _ if example != stored => out.push(format!("{path} is {example} but is kept as {stored}")),
        _ => {}
    }
}

/// `line` without a trailing `// …` comment. A `//` inside a string literal is kept.
fn strip_line_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    let bytes = line.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if in_string {
            match b {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_string = false,
                _ => {}
            }
        } else if b == b'"' {
            in_string = true;
        } else if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            return &line[..i];
        }
    }
    line
}

#[test]
fn every_settings_contract_example_loads_as_written() {
    let mut failures = Vec::new();
    for contract in CONTRACTS {
        let path = repo_root().join(contract);
        let markdown =
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let examples = settings_examples(&markdown);
        assert!(
            !examples.is_empty(),
            "{contract} shows no settings document — the scan is looking at the wrong file"
        );

        for example in examples {
            let written: Value = match serde_json::from_str(&example) {
                Ok(written) => written,
                Err(e) => {
                    failures.push(format!(
                        "{contract}: the example is not JSON: {e}\n{example}"
                    ));
                    continue;
                }
            };

            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("settings.json");
            fs::write(&file, &example).unwrap();
            let outcome = JsonFileSettingsStore::at(file.clone()).load();

            if outcome.status != LoadStatus::Loaded {
                // The store reports only that it recovered, so name the theme's own parse error
                // when there is one: it is the field this bug was about.
                let theme_error = written
                    .get("theme")
                    .and_then(|t| serde_json::from_value::<ThemePreference>(t.clone()).err())
                    .map(|e| format!(" (theme: {e})"))
                    .unwrap_or_default();
                failures.push(format!(
                    "{contract}: the example loads as {:?}{theme_error}, moved to .bak: {}, so a \
                     file written from it loses every setting:\n{example}",
                    outcome.status,
                    file.with_extension("json.bak").exists(),
                ));
                continue;
            }

            // Loaded is not enough: an unknown key is ignored and an out-of-range value clamped,
            // both silently. Save what loaded and require every value the example sets back as
            // written. The save goes to a fresh file, because a save over the example would carry
            // its unknown keys forward (rule S-5) and hide a misspelled one. The version is the one
            // field that legitimately moves on save.
            let saved = dir.path().join("saved.json");
            if let Err(e) = JsonFileSettingsStore::at(saved.clone()).save(&outcome.settings) {
                failures.push(format!("{contract}: the loaded example does not save: {e}"));
                continue;
            }
            let stored: Value = serde_json::from_str(&fs::read_to_string(&saved).unwrap()).unwrap();
            let mut example_fields = written;
            if let Value::Object(fields) = &mut example_fields {
                fields.remove("settings_version");
            }
            let mut diffs = Vec::new();
            differences("", &example_fields, &stored, &mut diffs);
            if !diffs.is_empty() {
                failures.push(format!(
                    "{contract}: the example loads, but not as written:\n  {}",
                    diffs.join("\n  ")
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// Feature 490 (contracts/plan-usage-wire.md W3, W4): a stored document with both plan-usage
/// fields loads them as written, and one written before the feature loads the defaults.
#[test]
fn the_plan_usage_settings_load_as_written_and_default_when_absent() {
    for (example, enabled, percent) in [
        (
            r#"{"settings_version":4,"theme":"dark","plan_usage_enabled":false,"plan_usage_warn_percent":65}"#,
            false,
            65,
        ),
        (r#"{"settings_version":4,"theme":"dark"}"#, true, 80),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        fs::write(&file, example).unwrap();
        let outcome = JsonFileSettingsStore::at(file).load();
        assert_eq!(outcome.status, LoadStatus::Loaded, "{example}");
        assert_eq!(outcome.settings.plan_usage_enabled, enabled, "{example}");
        assert_eq!(
            outcome.settings.plan_usage_warn_percent, percent,
            "{example}"
        );
    }
}
