//! The lookup of an unreported pull request at the end of a worker's turn (#2900): when it starts, how
//! long it holds back the idle notice, and whether its answer still counts.
//!
//! A pure step function: the caller keeps the [`TurnLookup`] of each unit, gives the time and carries
//! out the [`Effect`].

/// How long a lookup holds back the idle notice, in seconds. A held session is looked at every 5 s, so
/// the notice is at most 30 s late.
pub const LOOKUP_SECS: i64 = 25;

/// The last lookup of a unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnLookup {
    /// The key of the idle notice of the turn end it was started for.
    pub key: String,
    /// When it started, Unix seconds.
    pub since: i64,
    /// Whether it holds the notice back no more.
    pub over: bool,
}

/// What was seen of the turn end `key`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Observation<'a> {
    /// Its idle notice is due.
    Due {
        /// The notice's key.
        key: &'a str,
        /// Whether the unit's task awaits the report of a pull request.
        awaits_report: bool,
    },
    /// Its lookup has pull requests.
    Found {
        /// The key the lookup was started with.
        key: &'a str,
        /// Whether the unit still stands at that turn end.
        fit: bool,
    },
    /// Its lookup is over, whatever it found.
    Ended {
        /// The key the lookup was started with.
        key: &'a str,
    },
}

/// What the caller does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Start a lookup; the notice waits for it.
    LookUp,
    /// The notice waits.
    Hold,
    /// The notice goes out.
    Tell,
    /// The pull requests found are monitored.
    Go,
    /// What was found is dropped.
    Drop,
}

/// The lookup of a unit after `seen` at `now`, Unix seconds, and what to do.
pub fn step(
    lookup: Option<TurnLookup>,
    seen: Observation<'_>,
    now: i64,
) -> (Option<TurnLookup>, Option<Effect>) {
    let of = |key: &str| lookup.as_ref().filter(|l| l.key == key);
    let in_time = |l: &TurnLookup| !l.over && now - l.since < LOOKUP_SECS;
    let over = |l: &TurnLookup| {
        Some(TurnLookup {
            over: true,
            ..l.clone()
        })
    };
    match seen {
        Observation::Due { key, awaits_report } => match of(key) {
            Some(l) if in_time(l) => (lookup, Some(Effect::Hold)),
            Some(l) => (over(l), Some(Effect::Tell)),
            None if awaits_report => {
                let started = TurnLookup {
                    key: key.to_owned(),
                    since: now,
                    over: false,
                };
                (Some(started), Some(Effect::LookUp))
            }
            None => (lookup, Some(Effect::Tell)),
        },
        Observation::Found { key, fit } => {
            let go = fit && of(key).is_some_and(in_time);
            (lookup, Some(if go { Effect::Go } else { Effect::Drop }))
        }
        Observation::Ended { key } => match of(key) {
            Some(l) => (over(l), None),
            None => (lookup, None),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: i64 = 100;

    fn lookup(key: &str, over: bool) -> Option<TurnLookup> {
        Some(TurnLookup {
            key: key.to_owned(),
            since: START,
            over,
        })
    }

    fn due(awaits_report: bool) -> Observation<'static> {
        Observation::Due {
            key: "k",
            awaits_report,
        }
    }

    fn found(fit: bool) -> Observation<'static> {
        Observation::Found { key: "k", fit }
    }

    #[test]
    fn a_turn_end_that_awaits_a_report_is_looked_up_once_and_any_other_is_told() {
        for before in [None, lookup("earlier", false), lookup("earlier", true)] {
            assert_eq!(
                step(before.clone(), due(true), START),
                (lookup("k", false), Some(Effect::LookUp))
            );
            assert_eq!(
                step(before.clone(), due(false), START),
                (before, Some(Effect::Tell))
            );
        }
    }

    #[test]
    fn the_notice_waits_for_the_lookup_and_no_longer_than_its_limit() {
        for awaits in [true, false] {
            assert_eq!(
                step(lookup("k", false), due(awaits), START + LOOKUP_SECS - 1),
                (lookup("k", false), Some(Effect::Hold))
            );
            assert_eq!(
                step(lookup("k", false), due(awaits), START + LOOKUP_SECS),
                (lookup("k", true), Some(Effect::Tell))
            );
            assert_eq!(
                step(lookup("k", true), due(awaits), START + 1),
                (lookup("k", true), Some(Effect::Tell))
            );
        }
    }

    #[test]
    fn what_was_found_counts_only_in_time_and_at_the_same_turn_end() {
        let in_time = START + LOOKUP_SECS - 1;
        assert_eq!(
            step(lookup("k", false), found(true), in_time),
            (lookup("k", false), Some(Effect::Go))
        );
        for (state, fit, now) in [
            (lookup("k", false), false, in_time),
            (lookup("k", false), true, START + LOOKUP_SECS),
            (lookup("k", true), true, in_time),
            (lookup("later", false), true, in_time),
            (None, true, in_time),
        ] {
            assert_eq!(
                step(state.clone(), found(fit), now),
                (state, Some(Effect::Drop))
            );
        }
    }

    #[test]
    fn an_ended_lookup_lets_only_its_own_notice_go() {
        let ended = Observation::Ended { key: "k" };
        assert_eq!(
            step(lookup("k", false), ended, START),
            (lookup("k", true), None)
        );
        for state in [None, lookup("later", false)] {
            assert_eq!(step(state.clone(), ended, START), (state, None));
        }
    }
}
