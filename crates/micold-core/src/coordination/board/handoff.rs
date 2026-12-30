//! HANDOFF (#3159, `specs/3159-handoff-phase/`): after the merge the worker says whether the task
//! is complete. Its answers, when a report contradicts what is known, and what a report says about
//! the next step.

pub use crate::platform::client_api::messages::{Handoff, IssueAnswer};

use super::{latest, Evidence, Facts, PrEvidence, PrFacts, PrState};

/// The most entries of one list of a report.
const MAX_ENTRIES: usize = 50;

impl IssueAnswer {
    /// The text of the tool's argument.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::Open => "open",
            Self::None => "none",
        }
    }
}

impl Handoff {
    /// Why the report cannot stand, given whether a pull request of the task is not merged.
    pub fn contradiction(&self, unmerged: bool) -> Option<&'static str> {
        let lists = || self.changes_needed.iter().chain(&self.remaining);
        if self.changes_needed.len() > MAX_ENTRIES || self.remaining.len() > MAX_ENTRIES {
            return Some("a list of the report has at most 50 entries");
        }
        if lists().any(|entry| entry.trim().is_empty()) {
            return Some("an entry of changes_needed and of remaining must not be blank");
        }
        let nothing_left = self.changes_needed.is_empty() && self.remaining.is_empty();
        if self.prs_merged && unmerged {
            return Some("prs_merged is true, but a pull request of the task is not merged");
        }
        if !self.prs_merged && nothing_left {
            return Some("prs_merged is false: say in changes_needed or remaining what is left");
        }
        if self.issue == IssueAnswer::Open && nothing_left {
            return Some("issue is open: say in changes_needed or remaining what is left");
        }
        None
    }

    /// The report as people and the coordinator read it.
    pub fn text(&self) -> String {
        let mut text = format!(
            "Handoff: pull requests merged: {}; issue: {}.",
            if self.prs_merged { "yes" } else { "no" },
            self.issue.as_str()
        );
        for (title, entries) in [
            ("Changes needed", &self.changes_needed),
            ("Remaining", &self.remaining),
        ] {
            if !entries.is_empty() {
                text.push_str(&format!("\n{title}:"));
                for entry in entries {
                    text.push_str(&format!("\n- {entry}"));
                }
            }
        }
        text
    }
}

/// Whether every repository's latest pull request of `facts` is merged, and no older one is open
/// that the runtime would still merge. False without a pull request.
pub(super) fn all_merged(facts: &Facts) -> bool {
    let latest = latest(&facts.prs);
    !latest.is_empty()
        && latest.iter().all(|pr| pr.state == PrState::Merged)
        && (facts.prs.iter().all(|pr| pr.state != PrState::Open)
            || latest.iter().all(|pr| facts.merged_by_runtime(pr)))
}

/// Whether a pull request of `facts` was merged that no HANDOFF was entered for yet.
pub(super) fn merged_anew(facts: &Facts) -> bool {
    latest(&facts.prs)
        .into_iter()
        .any(|pr| !facts.evidence.has_handed(pr))
}

/// What an item enters HANDOFF with: its merged pull requests.
pub(super) fn handed(facts: &Facts) -> Evidence {
    let mut keys: Vec<String> = latest(&facts.prs).into_iter().map(PrFacts::key).collect();
    if keys.is_empty() {
        // Kept for a task without a pull request too: its card says when no report came.
        keys.push("none".to_owned());
    }
    let entry = || PrEvidence {
        handed: true,
        ..PrEvidence::default()
    };
    Evidence(keys.into_iter().map(|key| (key, entry())).collect())
}

#[cfg(test)]
mod tests;
