//! The board's limits and rules (#2814, FR-011, FR-012): the install's defaults (`[kanban]`), a
//! project's overrides and the values that hold once both are applied. Pure: the orchestrator reads
//! the file and stores the overrides.

use std::ops::RangeInclusive;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::board::Phase;
use crate::platform::setting_wire::{MAX_CI_BOUNCES, MAX_WAITING_IN_PLAN, REVIEW_REMINDER_HOURS};

/// How long an item in CI may have no check at all before the coordinator is told, in seconds
/// (FR-018).
pub const NO_CHECKS_AFTER_SECS: i64 = 600;

const LIMIT: RangeInclusive<u32> = 1..=100;
const GLOBAL_CAP: RangeInclusive<u32> = 1..=1000;
const RETURN_OVERFLOW: RangeInclusive<u32> = 0..=10;
const LABEL_CHARS: RangeInclusive<usize> = 1..=50;

/// The limits and rules of one project's board; the values a coordinator may set for itself are in
/// [`Pace`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "KanbanLimits")]
pub struct Limits {
    /// The most items in PLAN.
    pub plan: u32,
    /// The most items in IMPLEMENT; returning items may pass it by `return_overflow`.
    pub implement: u32,
    /// The most items in CI.
    pub ci: u32,
    /// The most items in REVIEW/SHIP.
    pub review_ship: u32,
    /// How far returning items may pass the limit of IMPLEMENT.
    pub return_overflow: u32,
    /// The issue label of an item that skips PLAN.
    pub fast_path_label: String,
    /// Whether a pull request without any check counts as green.
    pub no_checks_green: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            plan: 3,
            implement: 2,
            ci: 6,
            review_ship: 10,
            return_overflow: 1,
            fast_path_label: "fast-path".to_owned(),
            no_checks_green: false,
        }
    }
}

/// How fast the tasks of one coordinator go in one project (#3247): the values a project sets for all
/// of them and a coordinator may set for its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pace {
    /// How often failed checks return an item before a user is asked.
    pub max_ci_bounces: u32,
    /// Hours in REVIEW/SHIP after which the user is reminded.
    pub review_reminder_hours: u32,
    /// Whether the daemon starts the next queued task when the board has room (#2910).
    pub auto_start: bool,
    /// The most items of a project that wait in PLAN for IMPLEMENT before auto-start stops.
    pub max_waiting_in_plan: u32,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            max_ci_bounces: 3,
            review_reminder_hours: 24,
            auto_start: false,
            max_waiting_in_plan: 1,
        }
    }
}

impl Limits {
    /// The limit of `phase`; TODO and HANDOFF have none.
    pub fn of(&self, phase: Phase) -> Option<u32> {
        match phase {
            Phase::Todo | Phase::Handoff => None,
            Phase::Plan => Some(self.plan),
            Phase::Implement => Some(self.implement),
            Phase::Ci => Some(self.ci),
            Phase::ReviewShip => Some(self.review_ship),
        }
    }

    /// The bound of `phase` for a returning item: only IMPLEMENT has an overflow (FR-014).
    pub fn bound(&self, phase: Phase) -> Option<u32> {
        let limit = self.of(phase)?;
        Some(match phase {
            Phase::Implement => limit.saturating_add(self.return_overflow),
            _ => limit,
        })
    }
}

/// The install's defaults: what holds in a project without overrides, and the global cap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KanbanDefaults {
    /// The most items in PLAN and IMPLEMENT over all projects, for new starts (FR-015).
    pub global_cap: u32,
    /// The limits and rules.
    pub limits: Limits,
    /// The pace, where neither a coordinator nor the project says another.
    pub pace: Pace,
}

impl Default for KanbanDefaults {
    fn default() -> Self {
        Self {
            global_cap: 8,
            limits: Limits::default(),
            pace: Pace::default(),
        }
    }
}

/// Per-phase limits as written: each optional, unchecked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PhaseLimitsOverride {
    /// The limit of PLAN, 1 to 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<i64>,
    /// The limit of IMPLEMENT, 1 to 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub implement: Option<i64>,
    /// The limit of CI, 1 to 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ci: Option<i64>,
    /// The limit of REVIEW/SHIP, 1 to 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_ship: Option<i64>,
}

/// Rules as written: each optional, unchecked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct KanbanRulesOverride {
    /// Failed checks before a user is asked, 1 to 20.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_ci_bounces: Option<i64>,
    /// Returning items over the limit of IMPLEMENT, 0 to 10.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub return_overflow: Option<i64>,
    /// Hours before a reminder, 1 to 720.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_reminder_hours: Option<i64>,
    /// The fast-path label, 1 to 50 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fast_path_label: Option<String>,
    /// Whether no checks count as green.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub no_checks_green: Option<bool>,
    /// Whether queued tasks start by themselves when the board has room.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_start: Option<bool>,
    /// Items waiting in PLAN for IMPLEMENT before auto-start stops, 1 to 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_waiting_in_plan: Option<i64>,
}

/// A project's own values (FR-012): a missing field is the default. It has no global cap.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct KanbanOverride {
    /// The project's own limits.
    pub limits: PhaseLimitsOverride,
    /// The project's own rules.
    pub rules: KanbanRulesOverride,
}

/// The `[kanban]` table of the orchestrator's file, as written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct KanbanFile {
    /// `global_cap`, 1 to 1000.
    pub global_cap: Option<i64>,
    /// `[kanban.limits]`.
    pub limits: PhaseLimitsOverride,
    /// `[kanban.rules]`.
    pub rules: KanbanRulesOverride,
}

/// A value outside its range (`invalid_kanban`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidKanban {
    /// The field within the table, e.g. `limits.plan`.
    pub field: &'static str,
    /// What it must be.
    pub expected: String,
}

impl std::fmt::Display for InvalidKanban {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "`{}` must be {}", self.field, self.expected)
    }
}

impl std::error::Error for InvalidKanban {}

/// Writes `value` into `slot` when it is set and within `range`.
fn set(
    slot: &mut u32,
    field: &'static str,
    value: Option<i64>,
    range: RangeInclusive<u32>,
) -> Result<(), InvalidKanban> {
    let Some(value) = value else { return Ok(()) };
    match u32::try_from(value) {
        Ok(checked) if range.contains(&checked) => {
            *slot = checked;
            Ok(())
        }
        _ => Err(InvalidKanban {
            field,
            expected: format!("a whole number from {} to {}", range.start(), range.end()),
        }),
    }
}

impl KanbanOverride {
    /// The values that hold in a project with these overrides, or the first field out of range.
    pub fn resolve(&self, defaults: &KanbanDefaults) -> Result<(Limits, Pace), InvalidKanban> {
        apply(&defaults.limits, &defaults.pace, &self.limits, &self.rules)
    }
}

fn apply(
    defaults: &Limits,
    default_pace: &Pace,
    limits: &PhaseLimitsOverride,
    rules: &KanbanRulesOverride,
) -> Result<(Limits, Pace), InvalidKanban> {
    let mut out = defaults.clone();
    let mut pace = *default_pace;
    for (slot, field, value) in [
        (&mut out.plan, "limits.plan", limits.plan),
        (&mut out.implement, "limits.implement", limits.implement),
        (&mut out.ci, "limits.ci", limits.ci),
        (
            &mut out.review_ship,
            "limits.review_ship",
            limits.review_ship,
        ),
    ] {
        set(slot, field, value, LIMIT)?;
    }
    for (slot, field, value, range) in [
        (
            &mut pace.max_ci_bounces,
            "rules.max_ci_bounces",
            rules.max_ci_bounces,
            MAX_CI_BOUNCES,
        ),
        (
            &mut out.return_overflow,
            "rules.return_overflow",
            rules.return_overflow,
            RETURN_OVERFLOW,
        ),
        (
            &mut pace.review_reminder_hours,
            "rules.review_reminder_hours",
            rules.review_reminder_hours,
            REVIEW_REMINDER_HOURS,
        ),
        (
            &mut pace.max_waiting_in_plan,
            "rules.max_waiting_in_plan",
            rules.max_waiting_in_plan,
            MAX_WAITING_IN_PLAN,
        ),
    ] {
        set(slot, field, value, range)?;
    }
    if let Some(label) = &rules.fast_path_label {
        if !LABEL_CHARS.contains(&label.chars().count()) || label.trim() != label {
            return Err(InvalidKanban {
                field: "rules.fast_path_label",
                expected: format!(
                    "{} to {} characters without outer spaces",
                    LABEL_CHARS.start(),
                    LABEL_CHARS.end()
                ),
            });
        }
        out.fast_path_label.clone_from(label);
    }
    if let Some(green) = rules.no_checks_green {
        out.no_checks_green = green;
    }
    if let Some(auto) = rules.auto_start {
        pace.auto_start = auto;
    }
    Ok((out, pace))
}

impl KanbanFile {
    /// The install's defaults this table gives, built-in values elsewhere.
    pub fn resolve(&self) -> Result<KanbanDefaults, InvalidKanban> {
        let mut defaults = KanbanDefaults::default();
        set(
            &mut defaults.global_cap,
            "global_cap",
            self.global_cap,
            GLOBAL_CAP,
        )?;
        (defaults.limits, defaults.pace) =
            apply(&defaults.limits, &defaults.pace, &self.limits, &self.rules)?;
        Ok(defaults)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn over(json: serde_json::Value) -> Result<(Limits, Pace), InvalidKanban> {
        serde_json::from_value::<KanbanOverride>(json)
            .expect("an override")
            .resolve(&KanbanDefaults::default())
    }

    #[test]
    fn the_defaults_are_those_of_the_issue() {
        let d = KanbanFile::default().resolve().unwrap();
        assert_eq!(d, KanbanDefaults::default());
        let (l, p) = (&d.limits, &d.pace);
        assert_eq!((l.plan, l.implement, l.ci, l.review_ship), (3, 2, 6, 10));
        assert_eq!((p.max_ci_bounces, l.return_overflow), (3, 1));
        assert_eq!((p.review_reminder_hours, d.global_cap), (24, 8));
        assert_eq!(l.fast_path_label, "fast-path");
        assert!(!l.no_checks_green);
        assert!(!p.auto_start, "auto-start is off by default");
        assert_eq!(p.max_waiting_in_plan, 1);
        assert_eq!(l.of(Phase::Todo), None);
        assert_eq!(l.of(Phase::ReviewShip), Some(10));
    }

    #[test]
    fn an_override_changes_its_own_fields_only() {
        let got = over(serde_json::json!({
            "limits": {"plan": 1}, "rules": {"fast_path_label": "quick", "no_checks_green": true}
        }))
        .unwrap();
        let want = Limits {
            plan: 1,
            fast_path_label: "quick".into(),
            no_checks_green: true,
            ..Limits::default()
        };
        assert_eq!(got, (want, Pace::default()));
        assert_eq!(
            over(serde_json::json!({})).unwrap(),
            (Limits::default(), Pace::default())
        );
    }

    #[test]
    fn every_number_is_accepted_at_its_ends_and_refused_beyond_them() {
        for (table, key, low, high) in [
            ("limits", "plan", 1, 100),
            ("limits", "implement", 1, 100),
            ("limits", "ci", 1, 100),
            ("limits", "review_ship", 1, 100),
            ("rules", "max_ci_bounces", 1, 20),
            ("rules", "return_overflow", 0, 10),
            ("rules", "review_reminder_hours", 1, 720),
            ("rules", "max_waiting_in_plan", 1, 100),
        ] {
            let with = |value: i64| over(serde_json::json!({ table: { key: value } }));
            for ok in [low, high] {
                assert!(with(ok).is_ok(), "{table}.{key} = {ok}");
            }
            for bad in [low - 1, high + 1, -5, i64::MAX] {
                let error = with(bad).unwrap_err();
                assert_eq!(error.field, format!("{table}.{key}"), "{bad}");
                assert!(error.expected.contains(&high.to_string()), "{error}");
            }
        }
    }

    #[test]
    fn the_global_cap_has_its_own_range_and_no_override() {
        let cap = |value| KanbanFile {
            global_cap: Some(value),
            ..KanbanFile::default()
        };
        assert_eq!(cap(1000).resolve().unwrap().global_cap, 1000);
        for bad in [0, 1001] {
            assert_eq!(cap(bad).resolve().unwrap_err().field, "global_cap");
        }
        assert!(
            serde_json::from_value::<KanbanOverride>(serde_json::json!({"global_cap": 3})).is_err()
        );
    }

    #[test]
    fn the_label_is_1_to_50_characters() {
        let with = |label: &str| over(serde_json::json!({"rules": {"fast_path_label": label}}));
        assert!(with("x").is_ok());
        assert!(with(&"ż".repeat(50)).is_ok());
        for bad in ["", " x", &"x".repeat(51)] {
            assert_eq!(with(bad).unwrap_err().field, "rules.fast_path_label");
        }
    }

    /// The install's pace holds in a project that sets none, and stays beside what one sets.
    #[test]
    fn a_project_takes_the_installs_pace_for_what_it_does_not_set() {
        let file: KanbanFile =
            serde_json::from_value(serde_json::json!({"rules": {"max_ci_bounces": 5}})).unwrap();
        let defaults = file.resolve().unwrap();
        assert_eq!(defaults.pace.max_ci_bounces, 5);
        let own: KanbanOverride =
            serde_json::from_value(serde_json::json!({"rules": {"auto_start": true}})).unwrap();
        let (_, pace) = own.resolve(&defaults).unwrap();
        assert_eq!((pace.max_ci_bounces, pace.auto_start), (5, true));
    }

    #[test]
    fn auto_start_resolves_from_the_override() {
        let got =
            over(serde_json::json!({"rules": {"auto_start": true, "max_waiting_in_plan": 3}}))
                .unwrap();
        assert!(got.1.auto_start);
        assert_eq!(got.1.max_waiting_in_plan, 3);
        let error = over(serde_json::json!({"rules": {"max_waiting_in_plan": 0}})).unwrap_err();
        assert_eq!(error.field, "rules.max_waiting_in_plan");
        assert!(error.expected.contains("1 to 100"), "{error}");
    }
}
