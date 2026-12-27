//! Migration of a daemon's projects and per-daemon GitHub token into its orchestrator (#2126 M6,
//! FR-012, FR-024, contracts/migration.md step 1, `migration/1`), and of its projects' Jira
//! settings (#2126 M8, step 2, `migration/2`, format 2): the wire types and the pure merge rules
//! the orchestrator imports by.
//!
//! The rules: two projects are the same when their identity matches, so two daemons serving one
//! repository give one entry with both as placements, and one daemon with two paths of it gives
//! one entry with both paths; a project is imported at most once and a placement added at most
//! once; the token is named `daemon-<daemon>`, kept when a token of that name holds the same value,
//! and imported under `<name>-<daemon>` (then `-2`, `-3`, ...) when the name holds another. Applying
//! a plan and planning the same upload again changes nothing (a retry never duplicates, SC-010).
//! Step 2 imports Jira settings only, into entries that place the uploaded path, and fills only the
//! parts (connection, base URL) an entry lacks, so neither a retry nor a second daemon replaces
//! what an import or a user already stored.

use serde::{Deserialize, Serialize};

use crate::access::scoped_credential::SecretToken;
use crate::trackers::github_token_store::NAME_MAX;
use crate::workspaces::project_registry::{Placement, ProjectJira};

/// The orchestrator's and the daemon's capability for step 1.
pub const CAP_MIGRATION_1: &str = crate::coordination::work_order::CAP_MIGRATION;

/// The format of step 1: projects and the token.
pub const FORMAT_1: u32 = 1;

/// The orchestrator's and the daemon's capability for step 2 (#2126 M8).
pub const CAP_MIGRATION_2: &str = crate::coordination::work_order::CAP_MIGRATION_2;

/// The format of step 2: projects with their Jira settings, and no token.
pub const FORMAT_2: u32 = 2;

/// The largest upload a daemon sends; a larger one fails `too_large` and the daemon keeps its
/// files.
pub const MAX_UPLOAD_BYTES: usize = 1 << 20;

/// One of the daemon's projects, as `projects.json` lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadedProject {
    /// Its path on the daemon.
    pub path: String,
    /// Its display name.
    pub name: String,
    /// Its `origin` URL, when it has one.
    #[serde(default)]
    pub remote_url: Option<String>,
    /// Its identity, as `project_identity.rs` derives it.
    pub identity: String,
    /// Its default branch, when known.
    #[serde(default)]
    pub default_branch: Option<String>,
    /// Its Jira settings, in format 2 only, when it has any (#2126 M8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jira: Option<ProjectJira>,
}

/// The daemon's one upload (contracts/migration.md step 1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationUpload {
    /// [`FORMAT_1`] or [`FORMAT_2`].
    pub format: u32,
    /// The daemon's id for this migration, kept in its marker until the confirmation: a retry
    /// sends the same id.
    pub migration_id: String,
    /// The daemon's projects.
    pub projects: Vec<UploadedProject>,
    /// The per-daemon token (#2061 M5d2), when one is saved and not blank. Redacted when printed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<SecretToken>,
}

/// The orchestrator's answer to an imported upload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationAck {
    /// The upload's id.
    pub migration_id: String,
    /// The identities of the projects imported or already there.
    pub project_ids: Vec<String>,
    /// The name the token was imported or kept under.
    #[serde(default)]
    pub token_name: Option<String>,
    /// Whether the token had to take another name than `daemon-<daemon>` (the user is told).
    #[serde(default)]
    pub renamed: bool,
}

/// What the registry holds of one project before the import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownProject {
    /// Its identity.
    pub identity: String,
    /// Where it is placed.
    pub placements: Vec<Placement>,
    /// The Jira settings it holds already, when it holds any.
    pub jira: Option<ProjectJira>,
}

/// One project after the import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectImport {
    /// Its identity.
    pub identity: String,
    /// Its name, from the first path uploaded.
    pub name: String,
    /// Its repository URL, from the first path that has one.
    pub repository_url: Option<String>,
    /// Its default branch, from the first path that has one.
    pub default_branch: Option<String>,
    /// Whether the registry has no entry for it yet.
    pub new: bool,
    /// Every placement it has after the import: the known ones first, then the new ones.
    pub placements: Vec<Placement>,
    /// Step 2 only: the Jira settings to store, the held ones with each missing part filled from
    /// the first path that has a valid one; `None` when nothing is added.
    pub jira: Option<ProjectJira>,
    /// Whether the import adds a placement, the entry or its Jira settings: nothing to write
    /// otherwise.
    pub changed: bool,
}

/// What becomes of the uploaded token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenImport {
    /// A token of this name already holds the same value: it is kept, not added again.
    Keep(String),
    /// Added under this name; `renamed` when the plain name held another value.
    Add {
        /// The name.
        name: String,
        /// Whether it is not the plain `daemon-<daemon>`.
        renamed: bool,
    },
}

impl TokenImport {
    /// The name the token ends up under.
    pub fn name(&self) -> &str {
        match self {
            Self::Keep(name) | Self::Add { name, .. } => name,
        }
    }
}

/// The import of one upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationPlan {
    /// The uploaded projects, one per identity, in identity order.
    pub projects: Vec<ProjectImport>,
    /// The token, when one was uploaded.
    pub token: Option<TokenImport>,
}

/// Why the orchestrator refuses `upload` before it imports anything, when it does. Each step
/// carries only its own data (review A F9): step 1 no Jira settings, step 2 no token.
pub fn refusal(upload: &MigrationUpload) -> Option<&'static str> {
    match upload.format {
        FORMAT_1 if upload.projects.iter().any(|p| p.jira.is_some()) => {
            Some("Jira settings in a step 1 upload")
        }
        FORMAT_2 if upload.token.is_some() => Some("a token in a step 2 upload"),
        FORMAT_1 | FORMAT_2 => None,
        _ => Some("an unknown migration format"),
    }
}

/// Step 2's import (review A F2, F3): Jira settings only, for the entries that place one of the
/// uploaded paths on `daemon`; no entry, placement, URL or branch is added, so what the user removed
/// after step 1 stays removed. Each part (connection, base URL) is taken from the first path with a
/// valid one, only where the entry lacks that part, so a part the registry holds is never replaced.
fn jira_imports(
    daemon: &str,
    upload: &MigrationUpload,
    known: &[KnownProject],
) -> Vec<ProjectImport> {
    let mut projects: Vec<ProjectImport> = Vec::new();
    // Per entry in `projects`: the Jira settings it holds (known, or merged from an earlier path).
    let mut held: Vec<ProjectJira> = Vec::new();
    for uploaded in &upload.projects {
        let identity = uploaded.identity.trim();
        let placement = Placement {
            daemon: daemon.to_owned(),
            path: uploaded.path.clone(),
        };
        let Some(before) = known
            .iter()
            .find(|k| k.identity == identity && k.placements.contains(&placement))
        else {
            continue;
        };
        let index = match projects.iter().position(|p| p.identity == identity) {
            Some(index) => index,
            None => {
                projects.push(ProjectImport {
                    identity: identity.to_owned(),
                    name: uploaded.name.clone(),
                    repository_url: None,
                    default_branch: None,
                    new: false,
                    placements: before.placements.clone(),
                    jira: None,
                    changed: false,
                });
                held.push(before.jira.clone().unwrap_or_default());
                projects.len() - 1
            }
        };
        let Some(jira) = uploaded.jira.as_ref().and_then(|j| j.normalized().ok()) else {
            continue;
        };
        let slot = &mut held[index];
        let mut added = false;
        if slot.connection.is_none() && jira.connection.is_some() {
            slot.connection = jira.connection;
            added = true;
        }
        if slot.base_url.is_none() && jira.base_url.is_some() {
            slot.base_url = jira.base_url;
            added = true;
        }
        if added {
            projects[index].jira = Some(slot.clone());
            projects[index].changed = true;
        }
    }
    projects.sort_by(|a, b| a.identity.cmp(&b.identity));
    projects
}

/// The plain name of `daemon`'s token in the orchestrator's store.
pub fn token_name_for(daemon: &str) -> String {
    fit(&format!("daemon-{daemon}"))
}

/// `name` with no control character and at most [`NAME_MAX`] characters.
fn fit(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(NAME_MAX)
        .collect()
}

/// The import of `upload` from `daemon` into a registry holding `known`. `token_named(name)` is
/// `None` when no token has that name, `Some(true)` when one has it with the uploaded value and
/// `Some(false)` when one has it with another value.
pub fn plan(
    daemon: &str,
    upload: &MigrationUpload,
    known: &[KnownProject],
    token_named: impl Fn(&str) -> Option<bool>,
) -> MigrationPlan {
    if upload.format == FORMAT_2 {
        return MigrationPlan {
            projects: jira_imports(daemon, upload, known),
            token: None,
        };
    }
    let mut projects: Vec<ProjectImport> = Vec::new();
    for uploaded in &upload.projects {
        let identity = uploaded.identity.trim();
        if identity.is_empty() {
            continue;
        }
        let index = match projects.iter().position(|p| p.identity == identity) {
            Some(index) => index,
            None => {
                let before = known.iter().find(|k| k.identity == identity);
                projects.push(ProjectImport {
                    identity: identity.to_owned(),
                    name: uploaded.name.clone(),
                    repository_url: None,
                    default_branch: None,
                    new: before.is_none(),
                    placements: before.map(|k| k.placements.clone()).unwrap_or_default(),
                    jira: None,
                    changed: before.is_none(),
                });
                projects.len() - 1
            }
        };
        let entry = &mut projects[index];
        let fill = |slot: &mut Option<String>, value: &Option<String>| {
            if slot.is_none() {
                *slot = value.clone().filter(|v| !v.trim().is_empty());
            }
        };
        fill(&mut entry.repository_url, &uploaded.remote_url);
        fill(&mut entry.default_branch, &uploaded.default_branch);
        let placement = Placement {
            daemon: daemon.to_owned(),
            path: uploaded.path.clone(),
        };
        if !entry.placements.contains(&placement) {
            entry.placements.push(placement);
            entry.changed = true;
        }
    }
    projects.sort_by(|a, b| a.identity.cmp(&b.identity));
    let token = upload
        .token
        .as_ref()
        .filter(|t| !t.expose().trim().is_empty())
        .map(|_| token_import(daemon, &token_named));
    MigrationPlan { projects, token }
}

/// The name of the uploaded token: the plain `daemon-<daemon>`, then `daemon-<daemon>-<daemon>`,
/// then that with `-2`, `-3`… The counter is kept whole and the rest cut to make room, so every
/// candidate from the third on differs from the others and keeps the `daemon-` prefix the client's
/// notice looks for (review A F7). The store holds finitely many names, so the search ends at the
/// latest one past them.
fn token_import(daemon: &str, token_named: &impl Fn(&str) -> Option<bool>) -> TokenImport {
    let plain = token_name_for(daemon);
    let stem = fit(&format!("{plain}-{daemon}"));
    let candidates = std::iter::once(plain.clone())
        .chain(std::iter::once(stem.clone()))
        .chain((2_u64..).map(|n| {
            let counter = format!("-{n}");
            let room = NAME_MAX - counter.len();
            format!("{}{counter}", stem.chars().take(room).collect::<String>())
        }));
    for name in candidates {
        match token_named(&name) {
            None => {
                let renamed = name != plain;
                return TokenImport::Add { name, renamed };
            }
            Some(true) => return TokenImport::Keep(name),
            Some(false) => {}
        }
    }
    unreachable!("the candidates never run out")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn project(path: &str, identity: &str) -> UploadedProject {
        UploadedProject {
            path: path.into(),
            name: path.rsplit('/').next().unwrap().into(),
            remote_url: Some(format!(
                "https://{}.git",
                identity.trim_start_matches("remote:")
            )),
            identity: identity.into(),
            default_branch: Some("main".into()),
            jira: None,
        }
    }

    fn upload(projects: Vec<UploadedProject>, token: Option<&str>) -> MigrationUpload {
        MigrationUpload {
            format: FORMAT_1,
            migration_id: "m1".into(),
            projects,
            token: token.map(SecretToken::new),
        }
    }

    const A: &str = "remote:github.com/acme/app";
    const B: &str = "remote:github.com/acme/lib";

    #[test]
    fn two_paths_of_one_repository_give_one_entry_with_both_paths() {
        let plan = plan(
            "d1",
            &upload(vec![project("/w/app", A), project("/w/app-2", A)], None),
            &[],
            |_| None,
        );
        assert_eq!(plan.projects.len(), 1);
        let entry = &plan.projects[0];
        assert!(entry.new && entry.changed);
        let paths: Vec<&str> = entry.placements.iter().map(|p| p.path.as_str()).collect();
        assert_eq!(paths, ["/w/app", "/w/app-2"]);
        assert_eq!(entry.name, "app");
        assert_eq!(
            entry.repository_url.as_deref(),
            Some("https://github.com/acme/app.git")
        );
        assert_eq!(plan.token, None);
    }

    #[test]
    fn a_second_daemon_on_a_known_repository_becomes_a_placement_not_an_entry() {
        let known = [KnownProject {
            identity: A.into(),
            placements: vec![Placement {
                daemon: "d1".into(),
                path: "/w/app".into(),
            }],
            jira: None,
        }];
        let plan = plan(
            "d2",
            &upload(vec![project("/x/app", A)], None),
            &known,
            |_| None,
        );
        let entry = &plan.projects[0];
        assert!(!entry.new && entry.changed);
        let daemons: Vec<&str> = entry.placements.iter().map(|p| p.daemon.as_str()).collect();
        assert_eq!(daemons, ["d1", "d2"]);
    }

    fn jira(key: &str) -> ProjectJira {
        ProjectJira {
            connection: Some(crate::workspaces::project_registry::JiraLink {
                site: "https://acme.atlassian.net".into(),
                project_key: key.into(),
                email: "dev@acme.test".into(),
            }),
            base_url: None,
        }
    }

    fn with_jira(mut p: UploadedProject, key: &str) -> UploadedProject {
        p.jira = Some(jira(key));
        p
    }

    fn step_two(projects: Vec<UploadedProject>) -> MigrationUpload {
        MigrationUpload {
            format: FORMAT_2,
            ..upload(projects, None)
        }
    }

    fn placed(daemon: &str, paths: &[&str]) -> Vec<Placement> {
        paths
            .iter()
            .map(|path| Placement {
                daemon: daemon.into(),
                path: (*path).into(),
            })
            .collect()
    }

    fn known(
        identity: &str,
        placements: Vec<Placement>,
        jira: Option<ProjectJira>,
    ) -> KnownProject {
        KnownProject {
            identity: identity.into(),
            placements,
            jira,
        }
    }

    /// #2126 M8 (SC-010): step 2 brings each project's Jira settings in unchanged, each part from
    /// the first path that has a valid one; a project without any gets none, and a retry changes
    /// nothing.
    #[test]
    fn step_two_imports_each_projects_jira_settings_once() {
        let mut broken = project("/w/lib-bad", B);
        broken.jira = Some(ProjectJira {
            connection: None,
            base_url: Some("http://not-https".into()),
        });
        let up = step_two(vec![
            project("/w/app", A),
            with_jira(project("/w/app-2", A), "APP"),
            with_jira(project("/w/app-3", A), "OTHER"),
            broken,
            with_jira(project("/w/lib", B), "LIB"),
        ]);
        let registry = [
            known(A, placed("d1", &["/w/app", "/w/app-2", "/w/app-3"]), None),
            known(B, placed("d1", &["/w/lib-bad", "/w/lib"]), None),
        ];
        let first = plan("d1", &up, &registry, |_| None);
        let jiras: Vec<_> = first.projects.iter().map(|p| p.jira.clone()).collect();
        assert_eq!(jiras, [Some(jira("APP")), Some(jira("LIB"))]);
        let registry: Vec<KnownProject> = registry
            .iter()
            .zip(&first.projects)
            .map(|(k, p)| known(&k.identity, k.placements.clone(), p.jira.clone()))
            .collect();
        let again = plan("d1", &up, &registry, |_| None);
        assert!(
            again
                .projects
                .iter()
                .all(|p| !p.changed && p.jira.is_none()),
            "a retry changes nothing: {again:?}"
        );
    }

    /// #2126 M8 (review A F2): step 2 carries Jira settings only. It adds no entry for a project the
    /// registry does not hold, no placement this daemon no longer has, and no URL or branch, so a
    /// project or placement the user removed after step 1 stays removed.
    #[test]
    fn step_two_adds_no_entry_and_no_placement() {
        let up = step_two(vec![
            with_jira(project("/w/app", A), "APP"),
            with_jira(project("/w/gone", A), "GONE"),
            with_jira(project("/w/lib", B), "LIB"),
        ]);
        let registry = [known(A, placed("d1", &["/w/app"]), None)];
        let plan = plan("d1", &up, &registry, |_| None);
        assert_eq!(plan.projects.len(), 1, "{plan:?}");
        let entry = &plan.projects[0];
        assert_eq!(entry.identity, A);
        assert!(!entry.new);
        assert_eq!(entry.placements, placed("d1", &["/w/app"]));
        assert_eq!(
            (&entry.repository_url, &entry.default_branch),
            (&None, &None)
        );
        assert_eq!(entry.jira, Some(jira("APP")), "not the removed path's");
    }

    /// #2126 M8 (review A F3): each part is imported on its own, so a daemon whose project has only
    /// a base URL does not keep a later daemon's connection out; a part the registry holds (an
    /// earlier import or a user's edit) is never replaced.
    #[test]
    fn step_two_fills_each_missing_part_and_replaces_none() {
        let url_only = ProjectJira {
            connection: None,
            base_url: Some("https://jira.acme.test".into()),
        };
        let mut uploaded = with_jira(project("/x/app", A), "APP");
        uploaded.jira.as_mut().unwrap().base_url = Some("https://other.acme.test".into());
        let up = step_two(vec![uploaded]);
        let both = |key: &str| {
            known(
                A,
                placed("d2", &["/x/app"]),
                Some(ProjectJira {
                    connection: jira(key).connection,
                    ..url_only.clone()
                }),
            )
        };
        let filled = plan(
            "d2",
            &up,
            &[known(A, placed("d2", &["/x/app"]), Some(url_only.clone()))],
            |_| None,
        )
        .projects
        .remove(0);
        assert!(filled.changed);
        assert_eq!(
            filled.jira,
            Some(ProjectJira {
                connection: jira("APP").connection,
                ..url_only.clone()
            })
        );
        let kept = plan("d2", &up, &[both("MINE")], |_| None)
            .projects
            .remove(0);
        assert_eq!((kept.changed, kept.jira), (false, None));
    }

    /// #2126 M8 (review A F9, F5): an upload carries only its own step's data. A step 1 upload never
    /// sets Jira settings; a step 2 upload with a token, step 1 with Jira settings and an unknown
    /// format are refused.
    #[test]
    fn each_step_carries_only_its_own_data() {
        let app = with_jira(project("/w/app", A), "APP");
        let first = plan("d1", &upload(vec![app.clone()], None), &[], |_| None);
        assert_eq!(
            first.projects[0].jira, None,
            "step 1 imports no Jira settings"
        );
        assert!(refusal(&upload(vec![app.clone()], None)).is_some());
        assert_eq!(
            refusal(&upload(vec![project("/w/app", A)], Some("ghp_x"))),
            None
        );
        assert_eq!(refusal(&step_two(vec![app.clone()])), None);
        let mut with_token = step_two(vec![app]);
        with_token.token = Some(SecretToken::new("ghp_x"));
        assert!(refusal(&with_token).is_some());
        let unknown = MigrationUpload {
            format: 3,
            ..upload(vec![], None)
        };
        assert!(refusal(&unknown).is_some());
    }

    #[test]
    fn the_token_is_kept_for_an_equal_value_and_renamed_for_another() {
        let up = upload(vec![project("/w/app", A)], Some("ghp_x"));
        let fresh = plan("d1", &up, &[], |_| None);
        assert_eq!(
            fresh.token,
            Some(TokenImport::Add {
                name: "daemon-d1".into(),
                renamed: false
            })
        );
        let same = plan("d1", &up, &[], |n| (n == "daemon-d1").then_some(true));
        assert_eq!(same.token, Some(TokenImport::Keep("daemon-d1".into())));
        let other = plan("d1", &up, &[], |n| (n == "daemon-d1").then_some(false));
        assert_eq!(
            other.token,
            Some(TokenImport::Add {
                name: "daemon-d1-d1".into(),
                renamed: true
            })
        );
        let both = plan("d1", &up, &[], |n| match n {
            "daemon-d1" | "daemon-d1-d1" => Some(false),
            _ => None,
        });
        assert_eq!(both.token.unwrap().name(), "daemon-d1-d1-2");
        let blank = plan("d1", &upload(vec![], Some("  ")), &[], |_| None);
        assert_eq!(blank.token, None);
    }

    #[test]
    fn a_long_daemon_id_still_gives_a_valid_name() {
        let daemon = "d".repeat(128);
        let up = upload(vec![], Some("ghp_x"));
        let plain = token_name_for(&daemon);
        assert_eq!(plain.chars().count(), NAME_MAX);
        let renamed = plan(&daemon, &up, &[], |n| (n == plain).then_some(false))
            .token
            .unwrap();
        assert_ne!(renamed.name(), plain);
        assert!(renamed.name().chars().count() <= NAME_MAX, "{renamed:?}");
    }

    /// Review A F7: with a 63-character daemon id every renamed candidate still fits, keeps the
    /// `daemon-` prefix and its counter whole, and no two are alike, so the search ends.
    #[test]
    fn renamed_names_of_a_long_daemon_id_stay_distinct_and_keep_their_prefix() {
        let daemon = "d".repeat(63);
        let up = upload(vec![], Some("ghp_x"));
        let mut taken = std::collections::BTreeSet::new();
        for _ in 0..30 {
            let next = plan(&daemon, &up, &[], |n| taken.contains(n).then_some(false))
                .token
                .unwrap();
            let name = next.name().to_owned();
            assert!(name.chars().count() <= NAME_MAX, "{name}");
            assert!(name.starts_with("daemon-"), "{name}");
            assert!(taken.insert(name.clone()), "{name} was found twice");
        }
        assert!(taken.iter().any(|n| n.ends_with("-30")), "{taken:?}");
    }

    /// The property behind SC-010: for every upload drawn from a small space, importing it and
    /// planning the same upload again (a retry after a cut link) adds no entry, no placement and
    /// no token; and no identity appears twice.
    #[test]
    fn a_retried_upload_changes_nothing() {
        let identities = [A, B, "remote:github.com/other/x"];
        let mut seed = 0x2126_u64;
        let mut next = |n: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % n
        };
        for _ in 0..500 {
            let daemon = format!("d{}", next(3));
            let count = next(5);
            let projects: Vec<UploadedProject> = (0..count)
                .map(|_| {
                    let id = identities[next(3) as usize];
                    project(&format!("/p/{}", next(3)), id)
                })
                .collect();
            let token = (next(2) == 0).then_some("ghp_v");
            let up = upload(projects, token);
            let mut registry: BTreeMap<String, Vec<Placement>> = BTreeMap::new();
            if next(2) == 0 {
                registry.insert(
                    A.into(),
                    vec![Placement {
                        daemon: "d9".into(),
                        path: "/q".into(),
                    }],
                );
            }
            let mut tokens: BTreeMap<String, &str> = BTreeMap::new();
            if next(2) == 0 {
                tokens.insert(token_name_for(&daemon), "other");
            }
            let known = |r: &BTreeMap<String, Vec<Placement>>| -> Vec<KnownProject> {
                r.iter()
                    .map(|(identity, placements)| KnownProject {
                        identity: identity.clone(),
                        placements: placements.clone(),
                        jira: None,
                    })
                    .collect()
            };
            let first = plan(&daemon, &up, &known(&registry), |n| {
                tokens.get(n).map(|v| *v == "ghp_v")
            });
            let mut seen = std::collections::BTreeSet::new();
            for p in &first.projects {
                assert!(seen.insert(p.identity.clone()), "{first:?}");
                registry.insert(p.identity.clone(), p.placements.clone());
            }
            if let Some(TokenImport::Add { name, .. }) = &first.token {
                tokens.insert(name.clone(), "ghp_v");
            }
            let again = plan(&daemon, &up, &known(&registry), |n| {
                tokens.get(n).map(|v| *v == "ghp_v")
            });
            assert!(
                again.projects.iter().all(|p| !p.new && !p.changed),
                "{again:?}"
            );
            assert!(
                matches!(again.token, None | Some(TokenImport::Keep(_))),
                "{again:?}"
            );
            assert_eq!(
                again.token.as_ref().map(TokenImport::name),
                first.token.as_ref().map(TokenImport::name)
            );
        }
    }
}
