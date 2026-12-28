//! `worker.toml`, the file beside `daemon.toml` by which the listener tells a worker's daemon what
//! its pod was made with (#2996, research R12): the listener writes it with the pod, and the daemon
//! reads it at each start. Pure.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::coordination::worker_settings_view::Setting;
use crate::fleet::daemon_instance::worker_settings::source_hash;
use crate::fleet::daemon_instance::WorkerSettingsSpec;
use crate::sessions::additions::{Additions, Kind};

/// The file's name.
pub const WORKER_FILE: &str = "worker.toml";

/// What a worker's pod was made with. Keys of a later release are passed over.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkerFile {
    /// A daemon that starts again in its pod holds its resume (R5).
    pub hold_resume: bool,
    /// The [`source_hash`] of the project's values: which values a report of the daemon is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings_source: Option<String>,
    /// The script that runs before the sessions, at each start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub startup_script: Option<String>,
    /// Instructions, skills, hooks and MCP servers of the sessions.
    #[serde(flatten)]
    pub additions: Additions,
    /// Variables of the script and the sessions.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
}

impl WorkerFile {
    /// The file of a pod that is made now, of a project with `settings`. A value that no worker can
    /// have, which only the cluster can hold, is left out.
    #[must_use]
    pub fn of(settings: Option<&WorkerSettingsSpec>) -> Self {
        let value = |setting: &Setting| {
            let (value, _) = setting.usable(settings?)?;
            Some(value.to_owned())
        };
        let variables = settings.map_or(&[][..], |spec| &spec.env).iter();
        let variables = variables.filter_map(|variable| {
            let value = value(&Setting::env(&variable.name))?;
            Some((variable.name.clone(), value))
        });
        let named = |kind: Kind| {
            let all = settings.map_or(&[][..], |spec| spec.additions(kind)).iter();
            let all = all.filter_map(|one| {
                Some((
                    one.name.clone(),
                    value(&Setting::addition(kind, &one.name))?,
                ))
            });
            all.collect()
        };
        Self {
            hold_resume: true,
            settings_source: Some(source_hash(settings)),
            startup_script: value(&Setting::StartupScript),
            additions: Additions {
                instructions: value(&Setting::Instructions),
                skills: named(Kind::Skill),
                hooks: named(Kind::Hook),
                mcp_servers: named(Kind::McpServer),
            },
            env: variables.collect(),
        }
    }

    /// Its text.
    #[must_use]
    pub fn to_text(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// The file with this `text`; the error does not repeat the text.
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|error: toml::de::Error| error.message().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn spec(values: serde_json::Value) -> WorkerSettingsSpec {
        let mut spec = json!({"project": "p"});
        let fields = spec.as_object_mut().unwrap();
        fields.extend(values.as_object().unwrap().clone());
        serde_json::from_value(spec).unwrap()
    }

    #[test]
    fn a_script_and_variables_survive_the_file_as_they_are() {
        let script = "#!/bin/sh\necho \"\"\"it's\"\"\" '''\\x'''\r\n\techo ü\n\n";
        let values = spec(json!({
            "startupScript": {"value": script},
            "env": [{"name": "A", "value": " a\n\"b\" "}, {"name": "B", "value": ""}]
        }));
        let file = WorkerFile::of(Some(&values));
        assert_eq!(WorkerFile::parse(&file.to_text()), Ok(file.clone()));
        assert_eq!(file.startup_script.as_deref(), Some(script));
        assert_eq!(file.env["A"], " a\n\"b\" ");
        assert_eq!(file.env.len(), 2);
        assert_eq!(file.settings_source, Some(source_hash(Some(&values))));
    }

    /// T092: the additions of each kind, but those that no worker can have.
    #[test]
    fn additions_survive_the_file_as_they_are() {
        let hook = r#"{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "x"}]}]}}"#;
        let one = |name: &str, content: &str| json!({"name": name, "content": content});
        let file = WorkerFile::of(Some(&spec(json!({
            "env": [{"name": "A", "value": "1"}],
            "instructions": {"value": "be\nshort"},
            "skills": [one("a", "text\n"), one("../b", "x"), one("c", "---\nhooks: x\n---\n")],
            "hooks": [one("h", hook), one("i", "{}")],
            "mcpServers": [one("m", "{\"command\": \"db\"}")]
        }))));
        assert_eq!(WorkerFile::parse(&file.to_text()), Ok(file.clone()));
        let settings: Vec<String> = file.additions.settings().collect();
        assert_eq!(
            settings,
            ["instructions", "skill:a", "hook:h", "mcp_server:m"]
        );
        assert_eq!(file.additions.instructions.as_deref(), Some("be\nshort"));
        assert_eq!(file.additions.skills["a"], "text\n");
        assert_eq!(file.additions.hooks["h"], hook);
        assert_eq!(file.env["A"], "1");
    }

    #[test]
    fn a_project_without_values_has_only_the_hold_and_its_hash() {
        let file = WorkerFile::of(None);
        let hash = source_hash(None);
        let text = format!("hold_resume = true\nsettings_source = \"{hash}\"\n");
        assert_eq!(file.to_text(), text);
    }

    #[test]
    fn a_value_of_the_cluster_that_no_worker_can_have_is_left_out() {
        let file = WorkerFile::of(Some(&spec(json!({
            "startupScript": {"value": "export T=ghp_0123456789abcdefghij"},
            "env": [{"name": "PATH", "value": "/x"}, {"name": "2A", "value": "v"},
                    {"name": "OK", "value": "1"}]
        }))));
        assert_eq!(file.startup_script, None);
        assert_eq!(file.env.keys().collect::<Vec<_>>(), ["OK"]);
    }

    #[test]
    fn keys_of_a_later_release_are_passed_over_and_an_error_tells_no_value() {
        let file = WorkerFile::parse("hold_resume = true\nlater = 1\n").unwrap();
        assert!(file.hold_resume && file.settings_source.is_none());
        assert_eq!(WorkerFile::parse(""), Ok(WorkerFile::default()));
        let error = WorkerFile::parse("startup_script = \"very private").unwrap_err();
        assert!(!error.contains("private"), "{error}");
    }
}
