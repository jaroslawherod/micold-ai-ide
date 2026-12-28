//! The environment a session and a worktree setup script start with (#2175, FR-044 to FR-047).
//!
//! A child never inherits the daemon's whole environment: it gets the basics every program needs,
//! what the daemon itself sets for that session, and the variables its allowlist names, with the
//! daemon's value. This module is pure; the spawns in the daemon call it so the terminal, the
//! structured and the setup paths cannot drift.

use std::collections::{BTreeMap, BTreeSet};

use crate::fleet::worker_report::{NotInEffect, NotInEffectCause};

/// The variables every child gets from the daemon's environment, whatever the allowlist says.
/// `LC_*` is added by [`is_basic`].
pub const BASICS: &[&str] = &[
    "PATH",
    "HOME",
    "LANG",
    "USER",
    "LOGNAME",
    "SHELL",
    "TERM",
    "COLORTERM",
    "TMPDIR",
    "TZ",
];

/// The variables that place a provider's own configuration. The daemon consults them itself (it
/// finds a provider's sessions and sign-in by them), so a session must see the same place: they are
/// locations, not credentials, and they are reserved against the allowlist because the daemon owns
/// them.
pub const PROVIDER_DIRS: &[&str] = &[
    "CLAUDE_CONFIG_DIR",
    "CODEX_HOME",
    "COPILOT_HOME",
    "PI_CODING_AGENT_DIR",
];

/// Where the image keeps the plugins it brings (#3060): a person's own session enables one from there.
pub const PLUGIN_SEED_DIR: &str = "CLAUDE_CODE_PLUGIN_SEED_DIR";

/// What a Windows process cannot start without.
pub const WINDOWS_BASICS: &[&str] = &[
    "SystemRoot",
    "ComSpec",
    "PATHEXT",
    "USERPROFILE",
    "TEMP",
    "TMP",
];

/// Names the daemon or a credential owns, beyond `daemon_config`'s reserved list.
const ALSO_RESERVED: &[&str] = &["GIT_ASKPASS", "GIT_TERMINAL_PROMPT"];

/// The message a reserved name is refused with (spec US13 scenario 4).
pub const RESERVED_MESSAGE: &str = "This variable is set by the daemon or carries a credential; use the token store or an upstream credential instead";

/// Why an allowlist name is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameRefusal {
    /// Not `[A-Za-z_][A-Za-z0-9_]*`.
    Invalid(String),
    /// Set by the daemon or carrying a credential.
    Reserved(String),
}

impl NameRefusal {
    /// The stable code the client API answers with.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "env_name_invalid",
            Self::Reserved(_) => "env_reserved",
        }
    }

    /// The offending name.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Invalid(n) | Self::Reserved(n) => n,
        }
    }
}

impl std::fmt::Display for NameRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(n) => write!(
                f,
                "`{n}` is not a variable name (letters, digits and `_`, not starting with a digit)"
            ),
            Self::Reserved(n) => write!(f, "`{n}`: {RESERVED_MESSAGE}"),
        }
    }
}

/// Whether `name` is a well-formed variable name.
#[must_use]
pub fn is_valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether the daemon or a credential owns `name`, so it can never be allowlisted: the
/// configuration's reserved names (`GH_TOKEN`, `GITHUB_TOKEN`, `GIT_CONFIG_*`, `MICOLD_*`, ...)
/// plus `GIT_ASKPASS` and `GIT_TERMINAL_PROMPT`.
#[must_use]
pub fn is_reserved_env_name(name: &str) -> bool {
    crate::platform::daemon_config::is_reserved(name) || ALSO_RESERVED.contains(&name)
}

/// `name` as an allowlist entry: well formed and not reserved.
///
/// # Errors
/// [`NameRefusal`] says which rule it broke.
pub fn check_name(name: &str) -> Result<(), NameRefusal> {
    if !is_valid_name(name) {
        Err(NameRefusal::Invalid(name.to_owned()))
    } else if is_reserved_env_name(name) {
        Err(NameRefusal::Reserved(name.to_owned()))
    } else {
        Ok(())
    }
}

/// Trim every name, drop blanks and duplicates, and refuse the first bad one.
///
/// # Errors
/// [`NameRefusal`] for the first name that is not well formed or is reserved.
pub fn normalize_allowlist<S: AsRef<str>>(names: &[S]) -> Result<Vec<String>, NameRefusal> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for name in names {
        let name = name.as_ref().trim();
        if name.is_empty() {
            continue;
        }
        check_name(name)?;
        if seen.insert(name.to_owned()) {
            out.push(name.to_owned());
        }
    }
    Ok(out)
}

/// Whether the platform's basics include `name` (`LC_*`, the [`PROVIDER_DIRS`] and
/// [`PLUGIN_SEED_DIR`] always do).
#[must_use]
pub fn is_basic(name: &str) -> bool {
    if name.starts_with("LC_") || PROVIDER_DIRS.contains(&name) || name == PLUGIN_SEED_DIR {
        return true;
    }
    if cfg!(windows) {
        WINDOWS_BASICS.iter().any(|b| b.eq_ignore_ascii_case(name)) || BASICS.contains(&name)
    } else {
        BASICS.contains(&name)
    }
}

/// The child's environment: the basics found in `inherited`, then the allowlisted names found in
/// `inherited` (a name the daemon does not have stays unset), then `daemon_set`, which wins.
/// Reserved names in the allowlist are skipped; the daemon refuses them earlier, this is the net.
#[must_use]
pub fn build(
    inherited: &[(String, String)],
    daemon_set: &[(String, String)],
    allowlist: &[String],
) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut put = |key: &str, value: &str| {
        match out.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = value.to_owned(),
            None => out.push((key.to_owned(), value.to_owned())),
        };
    };
    for (key, value) in inherited {
        let listed = allowlist.iter().any(|n| n == key) && !is_reserved_env_name(key);
        if is_basic(key) || listed {
            put(key, value);
        }
    }
    for (key, value) in daemon_set {
        put(key, value);
    }
    out
}

/// The names of `inherited` that [`build`] leaves out for `allowlist`, sorted, for the upgrade
/// notice (FR-046). Names only.
#[must_use]
pub fn dropped_names(inherited: &[(String, String)], allowlist: &[String]) -> Vec<String> {
    let kept = build(inherited, &[], allowlist);
    let mut names: Vec<String> = inherited
        .iter()
        .map(|(k, _)| k.clone())
        .filter(|k| !kept.iter().any(|(n, _)| n == k))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The confirmed variables that the repository of the harness sets in its own `settings`, the text of
/// its `.claude/settings.json` (#2996 FR-022): the CLI gives its tools the repository's value.
#[must_use]
pub fn set_by_repository(confirmed: &BTreeMap<String, String>, settings: &str) -> Vec<NotInEffect> {
    let settings: serde_json::Value = serde_json::from_str(settings).unwrap_or_default();
    let own = |name: &&String| settings["env"].get(name.as_str()).is_some();
    let names = confirmed.keys().filter(own);
    let of = |name: &String| NotInEffect {
        setting: format!("env:{name}"),
        because: NotInEffectCause::Repository,
    };
    names.map(of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_confirmed_variable_that_the_repository_sets_is_not_in_effect() {
        let confirmed: BTreeMap<String, String> =
            ["A", "B"].map(|name| (name.into(), "1".into())).into();
        let of = |settings| {
            let all = set_by_repository(&confirmed, settings).into_iter();
            all.map(|one| one.setting).collect::<Vec<_>>()
        };
        assert_eq!(of(r#"{"env": {"B": "2", "C": "3"}}"#), ["env:B"]);
        for none in ["", "not json", "{}", r#"{"env": []}"#, r#"{"B": "2"}"#] {
            assert_eq!(of(none), Vec::<String>::new(), "{none:?}");
        }
    }

    fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
        items
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    fn get<'a>(env: &'a [(String, String)], key: &str) -> Option<&'a str> {
        env.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    #[test]
    fn the_basics_pass_and_another_daemon_variable_does_not() {
        let inherited = pairs(&[
            ("PATH", "/bin"),
            ("HOME", "/h"),
            ("LANG", "C"),
            ("LC_ALL", "C"),
            ("SECRET_PROBE", "x"),
        ]);
        let env = build(&inherited, &[], &[]);
        assert_eq!(get(&env, "PATH"), Some("/bin"));
        assert_eq!(get(&env, "LC_ALL"), Some("C"));
        let dirs = pairs(&[("CLAUDE_CONFIG_DIR", "/c"), ("COLORTERM", "truecolor")]);
        assert_eq!(
            build(&dirs, &[], &[]),
            dirs,
            "provider dirs and colour depth pass"
        );
        assert_eq!(get(&env, "SECRET_PROBE"), None);
    }

    #[test]
    fn an_allowlisted_name_passes_with_the_daemons_value() {
        let inherited = pairs(&[("SECRET_PROBE", "x")]);
        let env = build(&inherited, &[], &["SECRET_PROBE".to_owned()]);
        assert_eq!(get(&env, "SECRET_PROBE"), Some("x"));
    }

    #[test]
    fn an_allowlisted_name_the_daemon_lacks_stays_unset() {
        let env = build(&[], &[], &["NOT_THERE".to_owned()]);
        assert_eq!(get(&env, "NOT_THERE"), None);
    }

    #[test]
    fn daemon_set_variables_win_and_are_never_lost() {
        let inherited = pairs(&[("PATH", "/bin")]);
        let set = pairs(&[("PATH", "/shim:/bin"), ("MICOLD_TASK_ID", "t1")]);
        let env = build(&inherited, &set, &[]);
        assert_eq!(get(&env, "PATH"), Some("/shim:/bin"));
        assert_eq!(get(&env, "MICOLD_TASK_ID"), Some("t1"));
    }

    #[test]
    fn a_reserved_name_in_the_allowlist_is_never_passed() {
        let inherited = pairs(&[("GH_TOKEN", "v"), ("GIT_ASKPASS", "a")]);
        let allow = vec!["GH_TOKEN".to_owned(), "GIT_ASKPASS".to_owned()];
        assert!(build(&inherited, &[], &allow).is_empty());
    }

    #[test]
    fn reserved_names_cover_the_configuration_list_and_the_two_extras() {
        for name in [
            "GH_TOKEN",
            "GITHUB_TOKEN",
            "GIT_SSH_COMMAND",
            "GIT_CONFIG_COUNT",
            "GIT_CONFIG_KEY_0",
            "MICOLD_ORCHESTRATOR_SOCKET",
            "GIT_ASKPASS",
            "GIT_TERMINAL_PROMPT",
        ] {
            assert!(is_reserved_env_name(name), "{name}");
        }
        assert!(!is_reserved_env_name("SECRET_PROBE"));
    }

    #[test]
    fn reserved_parity_with_the_configuration_rule() {
        for name in [
            "PATH",
            "HOME",
            "TERM",
            "GH_HOST",
            "CLAUDE_CONFIG_DIR",
            "MICOLD_X",
        ] {
            assert_eq!(
                is_reserved_env_name(name),
                crate::platform::daemon_config::is_reserved(name)
            );
        }
    }

    #[test]
    fn names_are_validated_and_trimmed() {
        assert!(is_valid_name("A_b1"));
        assert!(!is_valid_name("1A"));
        assert!(!is_valid_name("A-B"));
        assert!(!is_valid_name(""));
        assert_eq!(
            normalize_allowlist(&[" FOO ", "", "FOO", "BAR"]).unwrap(),
            vec!["FOO".to_owned(), "BAR".to_owned()]
        );
        assert_eq!(
            normalize_allowlist(&["A B"]).unwrap_err().code(),
            "env_name_invalid"
        );
        let refused = normalize_allowlist(&["GH_TOKEN"]).unwrap_err();
        assert_eq!(refused.code(), "env_reserved");
        assert_eq!(refused.name(), "GH_TOKEN");
        assert!(refused.to_string().contains(RESERVED_MESSAGE));
    }

    #[test]
    fn dropped_names_lists_names_the_builder_leaves_out() {
        let inherited = pairs(&[("PATH", "/b"), ("B_KEY", "1"), ("A_KEY", "2"), ("C", "3")]);
        assert_eq!(
            dropped_names(&inherited, &["C".to_owned()]),
            vec!["A_KEY".to_owned(), "B_KEY".to_owned()]
        );
    }
}
