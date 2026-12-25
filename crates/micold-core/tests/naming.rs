//! T025 [US2] — worktree naming derivation (FR-005a/b, FR-006, FR-008, SC-003b).

use micold_core::workspaces::naming::{
    derive, display_name, parse_tags, slugify, ConventionalType, DerivedNames, NamingError, Tag,
    WorktreeNaming,
};

fn naming(type_: Option<ConventionalType>, ticket: Option<&str>, name: &str) -> WorktreeNaming {
    WorktreeNaming {
        type_,
        ticket: ticket.map(str::to_string),
        name: name.to_string(),
    }
}

#[test]
fn derives_dir_and_branch_with_ticket() {
    let got = derive(&naming(
        Some(ConventionalType::Feat),
        Some("ABC-123"),
        "Login page",
    ))
    .unwrap();
    assert_eq!(
        got,
        DerivedNames {
            dir_name: "feat-abc-123_login-page".to_string(),
            branch: "feat/abc-123_login-page".to_string(),
        }
    );
}

#[test]
fn omits_ticket_segment_when_absent() {
    let got = derive(&naming(Some(ConventionalType::Chore), None, "cleanup")).unwrap();
    assert_eq!(got.dir_name, "chore-cleanup");
    assert_eq!(got.branch, "chore/cleanup");
}

#[test]
fn blank_ticket_is_treated_as_absent() {
    let got = derive(&naming(Some(ConventionalType::Fix), Some("   "), "bug")).unwrap();
    assert_eq!(got.dir_name, "fix-bug");
    assert_eq!(got.branch, "fix/bug");
}

#[test]
fn slugifies_illegal_and_separator_characters() {
    // FR-008: separators / illegal chars are sanitized, not rejected.
    let got = derive(&naming(
        Some(ConventionalType::Fix),
        Some("#42!"),
        "Race/cond",
    ))
    .unwrap();
    assert_eq!(got.dir_name, "fix-42_race-cond");
    assert_eq!(got.branch, "fix/42_race-cond");
}

#[test]
fn missing_type_is_rejected() {
    let err = derive(&naming(None, None, "thing")).unwrap_err();
    assert_eq!(err, NamingError::NoType);
}

#[test]
fn empty_name_after_slug_is_rejected() {
    let err = derive(&naming(Some(ConventionalType::Feat), None, "!!!")).unwrap_err();
    assert_eq!(err, NamingError::EmptyNameAfterSlug);
}

#[test]
fn derived_dir_has_no_slash_and_branch_has_one() {
    // SC-003b structural guarantees.
    let got = derive(&naming(
        Some(ConventionalType::Docs),
        Some("T-9"),
        "read me",
    ))
    .unwrap();
    assert!(!got.dir_name.contains('/'));
    assert_eq!(got.branch.matches('/').count(), 1);
}

#[test]
fn deterministic() {
    let a = derive(&naming(
        Some(ConventionalType::Perf),
        Some("X1"),
        "Speed Up",
    ))
    .unwrap();
    let b = derive(&naming(
        Some(ConventionalType::Perf),
        Some("X1"),
        "Speed Up",
    ))
    .unwrap();
    assert_eq!(a, b);
}

#[test]
fn slugify_collapses_and_trims() {
    assert_eq!(slugify("  Hello --- World!!  "), "hello-world");
    assert_eq!(slugify("___"), "");
    assert_eq!(slugify("ABC"), "abc");
}

#[test]
fn slugify_guards_windows_reserved_names() {
    assert_eq!(slugify("CON"), "con-wt");
    assert_eq!(slugify("nul"), "nul-wt");
}

#[test]
fn every_conventional_type_has_a_lowercase_token() {
    for t in ConventionalType::ALL {
        let s = t.as_str();
        assert!(!s.is_empty());
        assert!(s.chars().all(|c| c.is_ascii_lowercase()));
    }
}

// --- Feature 008: friendly-name + tag derivation (contracts/naming-tags.md) ---

#[test]
fn parse_tags_type_and_issue() {
    assert_eq!(
        parse_tags("feat-abc-123_login-page"),
        vec![
            Tag::Type(ConventionalType::Feat),
            Tag::Issue("ABC-123".to_string()),
        ]
    );
}

#[test]
fn parse_tags_type_only_when_no_issue() {
    assert_eq!(
        parse_tags("fix-crash-on-open"),
        vec![Tag::Type(ConventionalType::Fix)]
    );
    assert_eq!(
        parse_tags("chore-bump-deps"),
        vec![Tag::Type(ConventionalType::Chore)]
    );
}

#[test]
fn a_number_in_a_name_is_never_a_ticket() {
    // BUG-003. No `_`, so there is no ticket to find — however much the tail looks like one.
    // `feat-reporting-2` is the case that was misread as issue `REPORTING-2`, which emptied the
    // descriptive remainder and made the whole label fall back to "Feat reporting 2".
    for (dir_name, expected) in [
        ("feat-add-retry-3", "Add retry 3"),
        ("feat-reporting-2", "Reporting 2"),
        ("feat-auth-2", "Auth 2"),
        ("feat-abc-123", "Abc 123"),
    ] {
        assert_eq!(
            parse_tags(dir_name),
            vec![Tag::Type(ConventionalType::Feat)],
            "{dir_name} has no ticket boundary, so it has no ticket"
        );
        assert_eq!(display_name(dir_name), expected);
    }
}

#[test]
fn parse_tags_untyped_when_no_known_type() {
    assert!(parse_tags("my-experiment").is_empty());
    assert!(parse_tags("main").is_empty());
}

#[test]
fn parse_tags_returns_at_most_one_type_and_issue() {
    let tags = parse_tags("feat-abc-123_def-456-thing");
    assert_eq!(tags.iter().filter(|t| matches!(t, Tag::Type(_))).count(), 1);
    assert_eq!(
        tags.iter().filter(|t| matches!(t, Tag::Issue(_))).count(),
        1
    );
    // Everything between the type and the boundary is the ticket; everything after it is the
    // name, digits and all.
    assert_eq!(tags[1], Tag::Issue("ABC-123".to_string()));
    assert_eq!(display_name("feat-abc-123_def-456-thing"), "Def 456 thing");
}

#[test]
fn parse_tags_never_yields_status() {
    for name in ["feat-x", "main", "fix-abc-1-y"] {
        assert!(parse_tags(name)
            .iter()
            .all(|t| !matches!(t, Tag::Status(_))));
    }
}

#[test]
fn display_name_strips_type_and_issue() {
    assert_eq!(display_name("feat-abc-123_login-page"), "Login page");
    assert_eq!(display_name("fix-crash-on-open"), "Crash on open");
    assert_eq!(display_name("chore-bump-deps"), "Bump deps");
}

#[test]
fn display_name_untyped_names() {
    assert_eq!(display_name("my-experiment"), "My experiment");
    assert_eq!(display_name("main"), "Main");
}

#[test]
fn display_name_falls_back_when_nothing_descriptive_remains() {
    // A boundary with nothing after it: readable form of the whole dir name, since the
    // alternative is an empty label.
    assert_eq!(display_name("feat-abc-123_"), "Feat abc 123");
    assert_eq!(display_name("feat"), "Feat");
}

#[test]
fn display_name_never_empty() {
    for name in ["feat-abc-123", "feat-abc-123_", "main", "x", "feat-x", "_"] {
        assert!(!display_name(name).is_empty());
    }
}

// =======================================================================================
// Feature 016 — the branch → directory inverse mapping (FR-014).
// =======================================================================================

use micold_core::workspaces::naming::dir_name_from_branch;

#[test]
fn dir_name_from_branch_inverts_the_derive_mapping() {
    // The round trip that matters: a branch `derive()` would have produced maps back to the
    // directory `derive()` would have produced alongside it — ticket and all, because the branch
    // carries the boundary too.
    for (type_, ticket, name) in [
        ("feat", Some("abc-123"), "login page"),
        ("fix", None, "crash on start"),
        ("chore", Some("x1"), "bump deps"),
        ("feat", Some("#123"), "login page"),
    ] {
        let derived = derive(&WorktreeNaming {
            type_: ConventionalType::from_token(type_),
            ticket: ticket.map(str::to_string),
            name: name.to_string(),
        })
        .unwrap();
        assert_eq!(
            dir_name_from_branch(&derived.branch),
            derived.dir_name,
            "branch {} should map back to its own directory",
            derived.branch
        );
        // …and the recovered directory carries the same tags the original does, which is the
        // point of the round trip being exact rather than merely close.
        assert_eq!(
            parse_tags(&dir_name_from_branch(&derived.branch)),
            parse_tags(&derived.dir_name)
        );
    }
}

/// The inverse carries a boundary across but never invents one: a branch written without `_` has
/// no ticket, however much a segment of it looks like one (BUG-003).
#[test]
fn dir_name_from_branch_never_invents_a_boundary() {
    let from_branch = dir_name_from_branch("feat/abc-123-login");
    assert_eq!(from_branch, "feat-abc-123-login");
    assert!(!from_branch.contains('_'));
    assert_eq!(
        parse_tags(&from_branch),
        vec![Tag::Type(ConventionalType::Feat)],
        "no boundary in the branch, no ticket in the directory"
    );
}

/// The cost of putting the boundary in the branch: a `snake_case` branch from outside this app is
/// read as ticketed, because `_` now means one thing everywhere and nothing can tell the two
/// apart. One wrong chip, and the name after the boundary still reads correctly — the alternative
/// was that a worktree created by *picking* an app-made branch silently lost its ticket.
#[test]
fn a_foreign_branch_written_with_underscores_is_read_as_ticketed() {
    assert_eq!(dir_name_from_branch("fix/some_bug"), "fix-some_bug");
    assert_eq!(
        parse_tags("fix-some_bug"),
        vec![
            Tag::Type(ConventionalType::Fix),
            Tag::Issue("SOME".to_string())
        ]
    );
    assert_eq!(display_name("fix-some_bug"), "Bug");
}

/// A boundary with nothing usable on one side of it is dropped rather than carried, so the
/// directory never starts or ends on one.
#[test]
fn dir_name_from_branch_drops_a_one_sided_boundary() {
    assert_eq!(dir_name_from_branch("feat/_x"), "feat-x");
    assert_eq!(dir_name_from_branch("feat/a_"), "feat-a");
    assert_eq!(dir_name_from_branch("feat/_"), "feat");
}

#[test]
fn dir_name_from_branch_flattens_every_segment() {
    assert_eq!(
        dir_name_from_branch("feat/abc-123-login"),
        "feat-abc-123-login"
    );
    assert_eq!(dir_name_from_branch("main"), "main");
    assert_eq!(
        dir_name_from_branch("feature/JIRA-9/Fix Thing"),
        "feature-jira-9-fix-thing"
    );
}

#[test]
fn dir_name_from_branch_slugifies_each_segment() {
    // Uppercase folded, punctuation collapsed to single dashes, no leading/trailing dash.
    // `_` survives — it is the ticket boundary now (BUG-003), even in a branch that never meant
    // it as one. See `a_foreign_branch_written_with_underscores_is_read_as_ticketed`.
    assert_eq!(dir_name_from_branch("Feat/Login_Page!"), "feat-login_page");
    assert_eq!(dir_name_from_branch("a//b"), "a-b");
    assert_eq!(
        dir_name_from_branch("/leading/trailing/"),
        "leading-trailing"
    );
}

#[test]
fn dir_name_from_branch_keeps_the_windows_reserved_name_guard() {
    // Inherited from `slugify` — a directory literally named `con` is unusable on Windows
    // (Constitution Principle VI).
    assert_eq!(dir_name_from_branch("con"), "con-wt");
    assert_eq!(dir_name_from_branch("feat/con"), "feat-con-wt");
}

#[test]
fn dir_name_from_branch_yields_empty_when_nothing_usable_remains() {
    // Callers treat empty as "cannot derive a directory" rather than creating `.claude/worktrees/`.
    assert_eq!(dir_name_from_branch("///"), "");
    assert_eq!(dir_name_from_branch("!!!"), "");
}

#[test]
fn dir_name_from_branch_output_is_always_a_valid_directory_segment() {
    for branch in [
        "feat/x",
        "Feat/ABC-1/Some Name",
        "release/v1.2.3",
        "a/b/c/d",
    ] {
        let dir = dir_name_from_branch(branch);
        assert!(!dir.is_empty());
        assert!(!dir.starts_with('-') && !dir.ends_with('-'), "{dir}");
        assert!(
            dir.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_'),
            "{dir} must be [a-z0-9-_] only"
        );
        assert!(
            !dir.starts_with('_') && !dir.ends_with('_'),
            "{dir} must not begin or end on a boundary"
        );
    }
}

// =======================================================================================
// BUG-003 — the ticket boundary. A directory name says whether it has a ticket instead of
// being asked to look like one.
// =======================================================================================

/// The property the whole scheme rests on: `slugify` maps every non-alphanumeric character to
/// `-`, so a derived name can never contain `_`. That is what frees the character to mean
/// exactly one thing.
#[test]
fn slugify_can_never_produce_the_ticket_boundary() {
    for raw in ["a_b", "Login_Page!", "___", "ABC_123_x"] {
        assert!(
            !slugify(raw).contains('_'),
            "slugify({raw:?}) = {:?}",
            slugify(raw)
        );
    }
}

/// A GitHub/GitLab reference is a bare number, which the old pair rule could not recognise at
/// all — `#123` slugified to `123`, failed the "starts with a letter" test, and was dropped
/// silently while its digits leaked into the display name.
#[test]
fn a_numeric_ticket_is_kept_and_rendered_as_an_issue_number() {
    let got = derive(&naming(
        Some(ConventionalType::Feat),
        Some("#123"),
        "Login page",
    ))
    .unwrap();
    assert_eq!(got.dir_name, "feat-123_login-page");
    assert_eq!(got.branch, "feat/123_login-page");
    assert_eq!(
        parse_tags(&got.dir_name),
        vec![
            Tag::Type(ConventionalType::Feat),
            Tag::Issue("#123".to_string())
        ]
    );
    assert_eq!(display_name(&got.dir_name), "Login page");
}

/// Anything that is not all digits is a tracker key, upper-cased the way its tracker writes it.
#[test]
fn a_key_shaped_ticket_is_upper_cased() {
    for (ticket, expected) in [("abc-123", "ABC-123"), ("gh-42", "GH-42"), ("x1", "X1")] {
        let dir_name = format!("feat-{ticket}_login");
        assert_eq!(
            parse_tags(&dir_name),
            vec![
                Tag::Type(ConventionalType::Feat),
                Tag::Issue(expected.to_string())
            ],
            "{dir_name}"
        );
    }
}

/// The boundary is what marks the ticket, not the type — a directory name that never got a
/// recognised type still says where its ticket ends.
#[test]
fn an_untyped_name_can_still_carry_a_ticket() {
    assert_eq!(
        parse_tags("abc-123_login-page"),
        vec![Tag::Issue("ABC-123".to_string())]
    );
    assert_eq!(display_name("abc-123_login-page"), "Login page");
}

/// A boundary with nothing before it is not a ticket. Hand-made directories are the only way to
/// reach this, and an empty chip is worse than no chip.
#[test]
fn a_boundary_with_nothing_before_it_yields_no_ticket() {
    assert_eq!(
        parse_tags("feat_login-page"),
        vec![Tag::Type(ConventionalType::Feat)]
    );
    assert_eq!(display_name("feat_login-page"), "Login page");
    assert!(parse_tags("_login").is_empty());
    assert_eq!(display_name("_login"), "Login");
}

/// Only the FIRST boundary divides; a second one is just a separator inside the name, because a
/// derived name has at most one and a hand-made one must still render.
#[test]
fn a_second_boundary_is_part_of_the_name() {
    assert_eq!(
        parse_tags("feat-abc-1_a_b"),
        vec![
            Tag::Type(ConventionalType::Feat),
            Tag::Issue("ABC-1".to_string())
        ]
    );
    assert_eq!(display_name("feat-abc-1_a_b"), "A b");
}

/// SC-001: the branch and directory the `create_worktree` tool derives equal the form's, for every
/// type, with and without a ticket, and for the names that stress the slug rules.
#[test]
fn the_tool_derives_the_same_names_as_the_form() {
    use micold_core::platform::mcp::tools::{parse_call, Operation};
    use serde_json::json;

    // The derived strings themselves, literally, for every type (SC-001): the table below only
    // proves tool and form agree, this proves what they agree on.
    for type_ in ConventionalType::ALL {
        let t = type_.as_str();
        let tool = |args: serde_json::Value| {
            let Operation::CreateWorktree(request) = parse_call("create_worktree", &args).unwrap()
            else {
                panic!("not a create_worktree")
            };
            derive(&request.naming().unwrap()).unwrap()
        };
        let plain = tool(json!({"type": t, "name": "login crash"}));
        assert_eq!(plain.branch, format!("{t}/login-crash"));
        assert_eq!(plain.dir_name, format!("{t}-login-crash"));
        let ticketed = tool(json!({"type": t, "ticket": "ABC-123", "name": "login crash"}));
        assert_eq!(ticketed.branch, format!("{t}/abc-123_login-crash"));
        assert_eq!(ticketed.dir_name, format!("{t}-abc-123_login-crash"));
    }

    let long = "a very long description ".repeat(20);
    let tickets = [None, Some("ABC-123"), Some("#123"), Some("   "), Some("")];
    let names = ["login crash", "con", "Dark mode", long.as_str()];
    for type_ in ConventionalType::ALL {
        for ticket in tickets {
            for name in names {
                let mut args = json!({"type": type_.as_str(), "name": name});
                if let Some(ticket) = ticket {
                    args["ticket"] = json!(ticket);
                }
                let Operation::CreateWorktree(request) =
                    parse_call("create_worktree", &args).unwrap()
                else {
                    panic!("not a create_worktree")
                };
                let tool = derive(&request.naming().unwrap());
                let form = derive(&naming(Some(*type_), ticket, name));
                assert_eq!(tool, form, "{args}");
                assert!(tool.is_ok(), "{args}");
            }
        }
    }
}

// --- 550 US3: naming from an issue (FR-005, FR-006) ---------------------------------------------

mod from_issue {
    use super::*;
    use micold_core::trackers::github::Issue;
    use micold_core::trackers::issue_types::{default_mapping, LabelTypeEntry};
    use micold_core::workspaces::naming::{name_from_title, naming_for_issue};

    fn issue(number: u64, title: &str, labels: &[&str]) -> Issue {
        Issue::new(
            number,
            title.to_string(),
            labels.iter().map(|l| l.to_string()).collect(),
            String::new(),
        )
    }

    #[test]
    fn the_number_is_the_ticket_the_title_the_name_and_a_label_the_type() {
        let got = naming_for_issue(&issue(123, "Login crash", &["bug"]), &default_mapping());
        assert_eq!(
            got,
            naming(Some(ConventionalType::Fix), Some("123"), "Login crash")
        );
    }

    #[test]
    fn a_title_over_fifty_characters_is_cut_as_the_form_cuts_it() {
        let title = "Login crash when the user opens the project settings dialog twice";
        let got = naming_for_issue(&issue(9, title, &["bug"]), &default_mapping());
        assert_eq!(got.name, name_from_title(title));
        assert_eq!(got.name, "Login crash when the user opens the project");
        assert!(slugify(&got.name).len() <= 50, "{}", got.name);
        let names = derive(&got).unwrap();
        assert_eq!(
            names.branch,
            "fix/9_login-crash-when-the-user-opens-the-project"
        );
        assert_eq!(
            names.dir_name,
            "fix-9_login-crash-when-the-user-opens-the-project"
        );
    }

    #[test]
    fn the_first_mapping_entry_that_matches_wins_ignoring_case() {
        let mapping = vec![
            LabelTypeEntry {
                label: "Docs".into(),
                type_: ConventionalType::Docs,
            },
            LabelTypeEntry {
                label: "bug".into(),
                type_: ConventionalType::Fix,
            },
        ];
        let got = naming_for_issue(&issue(1, "x", &["BUG", "docs"]), &mapping);
        assert_eq!(got.type_, Some(ConventionalType::Docs));
    }

    #[test]
    fn no_matching_label_gives_no_type() {
        let got = naming_for_issue(&issue(1, "x", &["question"]), &default_mapping());
        assert_eq!(got.type_, None);
    }

    #[test]
    fn explicit_values_replace_the_issues_and_absent_ones_keep_them() {
        let base = naming_for_issue(&issue(123, "Login crash", &["bug"]), &default_mapping());
        let got = base.clone().overridden_by(
            Some(ConventionalType::Chore),
            Some("ABC-1".into()),
            Some("Other".into()),
        );
        assert_eq!(
            got,
            naming(Some(ConventionalType::Chore), Some("ABC-1"), "Other")
        );
        assert_eq!(base.clone().overridden_by(None, None, None), base);
        let only_type = base
            .clone()
            .overridden_by(Some(ConventionalType::Docs), None, None);
        assert_eq!(only_type.type_, Some(ConventionalType::Docs));
        assert_eq!(only_type.ticket, base.ticket);
        assert_eq!(only_type.name, base.name);
    }

    #[test]
    fn an_explicit_name_replaces_a_long_title_whole() {
        let title = "a ".repeat(60);
        let base = naming_for_issue(&issue(5, &title, &["bug"]), &default_mapping());
        let got = base.overridden_by(None, None, Some("short".into()));
        assert_eq!(got.name, "short");
    }
}

// --- 533: naming from a Jira issue (contracts/issue-naming.md §1) --------------------------------

mod from_jira_issue {
    use super::*;
    use micold_core::trackers::github::Issue;
    use micold_core::trackers::issue_types::default_mapping;
    use micold_core::trackers::jira::ProjectKey;
    use micold_core::workspaces::naming::{derive, naming_for_issue, parse_tags, Tag};

    fn jira(key: &str, number: u64, summary: &str) -> Issue {
        Issue::jira(key, number, summary.to_string(), vec![], String::new())
    }

    #[test]
    fn the_key_is_the_ticket_and_the_issue_type_the_worktree_type() {
        let issue = jira("ABC-123", 123, "Add login rate limit").with_type_name("Bug");
        let got = naming_for_issue(&issue, &default_mapping());
        assert_eq!(
            got,
            naming(
                Some(ConventionalType::Fix),
                Some("ABC-123"),
                "Add login rate limit"
            )
        );
        let names = derive(&got).unwrap();
        assert_eq!(names.branch, "fix/abc-123_add-login-rate-limit");
        assert_eq!(names.dir_name, "fix-abc-123_add-login-rate-limit");
        assert_eq!(
            parse_tags(&names.dir_name),
            [
                Tag::Type(ConventionalType::Fix),
                Tag::Issue("ABC-123".into())
            ],
            "the sidebar tag upper-cases the key again"
        );
    }

    #[test]
    fn without_a_matching_type_name_or_label_no_type_is_chosen() {
        let got = naming_for_issue(
            &jira("ABC-1", 1, "x").with_type_name("Task"),
            &default_mapping(),
        );
        assert_eq!(got.type_, None);
    }

    #[test]
    fn the_naming_rule_accepts_every_key_a_project_can_have() {
        // ProjectKey allows [A-Z][A-Z0-9_]{1,9}: two to ten characters. `derive` slugifies any
        // ticket, so none is refused; an underscore becomes a dash and the tag reads back upper-case.
        let mut seen = 0;
        for project in ["AB", "A1", "A_B", "ABCDEFGHIJ", "X9_Z"] {
            let key = ProjectKey::parse(project).expect("a valid project key");
            let ticket = format!("{key}-7");
            let issue = jira(&ticket, 7, "Fix it").with_type_name("Bug");
            let names = derive(&naming_for_issue(&issue, &default_mapping())).unwrap();
            let slug = ticket.to_ascii_lowercase().replace('_', "-");
            assert_eq!(names.branch, format!("fix/{slug}_fix-it"));
            assert_eq!(
                parse_tags(&names.dir_name)[1],
                Tag::Issue(slug.to_ascii_uppercase())
            );
            seen += 1;
        }
        assert_eq!(seen, 5);
    }

    #[test]
    fn a_one_letter_project_key_is_never_a_valid_key_but_its_ticket_still_names_a_worktree() {
        assert!(ProjectKey::parse("A").is_err(), "the connection refuses it");
        // An issue read from a site whose key is shorter than that still has a visible,
        // editable ticket and a creatable worktree.
        let issue = jira("A-1", 1, "Short key");
        assert_eq!(issue.ticket(), "A-1");
        let got = naming_for_issue(&issue, &default_mapping());
        assert_eq!(got.ticket.as_deref(), Some("A-1"));
        let names = derive(&WorktreeNaming {
            type_: Some(ConventionalType::Feat),
            ..got
        })
        .unwrap();
        assert_eq!(names.branch, "feat/a-1_short-key");
        assert_eq!(parse_tags(&names.dir_name)[1], Tag::Issue("A-1".into()));
    }
}
