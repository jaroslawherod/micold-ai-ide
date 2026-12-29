//! The hand-off of a finished task (#3060, FR-028 to FR-033): one more turn of its worker once the task is
//! Done, in which it settles the issue. [`step`] is the whole of its rules
//! (`specs/3060-project-flows/data-model.md`, *Transitions*); the orchestrator drives it.

/// How long a try may take, in seconds: the wait for the session, and then the turn.
pub const TRY_SECS: i64 = 30 * 60;
/// How many tries there are: a prompt that was typed and a start that failed both count.
pub const TRIES: u32 = 2;

/// Where a hand-off stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandOffState {
    /// It waits for the worker's session.
    Due,
    /// Its prompt was typed.
    Running,
    /// The worker reported it.
    Ended,
    /// It was given up.
    GivenUp,
}

impl HandOffState {
    /// Every state.
    pub const ALL: [Self; 4] = [Self::Due, Self::Running, Self::Ended, Self::GivenUp];

    /// The stored text.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Due => "due",
            Self::Running => "running",
            Self::Ended => "ended",
            Self::GivenUp => "given_up",
        }
    }

    /// Whether the worker is still needed for it.
    #[must_use]
    pub fn is_open(self) -> bool {
        matches!(self, Self::Due | Self::Running)
    }

    /// The state stored as `text`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.as_str() == text)
    }
}

/// What the worker said of the issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandOffOutcome {
    /// Every acceptance line holds, and nothing is left.
    Finished,
    /// Something is left.
    Left,
}

impl HandOffOutcome {
    /// The stored text, which is also what the worker says.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Finished => "finished",
            Self::Left => "left",
        }
    }

    /// The outcome named `text`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let all = [Self::Finished, Self::Left];
        all.into_iter().find(|outcome| outcome.as_str() == text)
    }
}

/// The hand-off of a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandOff {
    /// Where it stands.
    pub state: HandOffState,
    /// The tries so far.
    pub tries: u32,
    /// Since when this try waits for its session; once it is over, when it ended. Unix seconds.
    pub since: i64,
    /// When the last prompt was typed.
    pub prompted_at: Option<i64>,
    /// What the worker reported.
    pub outcome: Option<HandOffOutcome>,
    /// The worker's text, or why a try failed.
    pub note: Option<String>,
}

/// What becomes of a message for the worker of a finished task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    /// It goes to the worker, whose hand-off is not over.
    Deliver,
    /// Nothing is stored or typed, and the sender reads why.
    Refuse(&'static str),
}

/// What becomes of a message for the worker of a task that is Done, whose hand-off is in `state`; a task
/// without one is over with its last turn (FR-033, FR-034). It does not ask who runs a session there.
#[must_use]
pub fn message_to_finished(state: Option<HandOffState>) -> Message {
    match state {
        Some(HandOffState::Due | HandOffState::Running) => Message::Deliver,
        Some(HandOffState::Ended | HandOffState::GivenUp) | None => Message::Refuse(
            "the task of this worker is finished, and nobody reads what you send it: for more work, \
             make a new task",
        ),
    }
}

/// What a look at the worker found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Observation<'a> {
    /// Its session waits for room on its machine.
    NoRoom,
    /// Nothing new: it is not there yet, or in a turn.
    Waits,
    /// Its session is live and in no turn: the prompt goes in.
    Ready,
    /// This try failed, and why: the session did not start, ended, or its turn did without a report.
    Failed(&'a str),
    /// There is no worker to come back, and why.
    Lost(&'a str),
    /// The worker reported.
    Reported(HandOffOutcome, &'a str),
}

impl HandOff {
    /// The hand-off of a task that is Done since `now`.
    #[must_use]
    pub fn due(now: i64) -> Self {
        Self {
            state: HandOffState::Due,
            tries: 0,
            since: now,
            prompted_at: None,
            outcome: None,
            note: None,
        }
    }

    /// Whether the worker is still needed for it.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.state.is_open()
    }

    /// Whether a report of the worker counts: it was asked for one. A worker that passed the time is
    /// asked again, and may answer the first prompt meanwhile.
    #[must_use]
    pub fn takes_report(&self) -> bool {
        self.is_open() && self.prompted_at.is_some()
    }

    /// Another try, or none when `tries` were all.
    fn again(self, tries: u32, why: &str, now: i64) -> Self {
        let left = tries < TRIES;
        Self {
            state: if left {
                HandOffState::Due
            } else {
                HandOffState::GivenUp
            },
            tries,
            since: now,
            note: Some(why.to_owned()),
            ..self
        }
    }
}

/// `hand_off` after `seen` at `now`. One that is over stays as it is.
#[must_use]
pub fn step(hand_off: HandOff, seen: Observation<'_>, now: i64) -> HandOff {
    if !hand_off.is_open() {
        return hand_off;
    }
    let due = hand_off.state == HandOffState::Due;
    let begun = if due { None } else { hand_off.prompted_at }.unwrap_or(hand_off.since);
    let over = now - begun >= TRY_SECS;
    // A prompt was counted when it was typed.
    let tries = hand_off.tries + u32::from(due);
    match seen {
        Observation::NoRoom if due => HandOff {
            since: now,
            ..hand_off
        },
        Observation::Ready if due => HandOff {
            state: HandOffState::Running,
            tries,
            prompted_at: Some(now),
            ..hand_off
        },
        Observation::Reported(outcome, note) if hand_off.takes_report() => HandOff {
            state: HandOffState::Ended,
            since: now,
            outcome: Some(outcome),
            note: Some(note.to_owned()),
            ..hand_off
        },
        Observation::Failed(why) => hand_off.again(tries, why, now),
        Observation::Lost(why) => HandOff {
            state: HandOffState::GivenUp,
            since: now,
            note: Some(why.to_owned()),
            ..hand_off
        },
        _ if over && due => hand_off.again(tries, "its worker was not free within 30 minutes", now),
        _ if over => hand_off.again(tries, "it was not reported within 30 minutes", now),
        _ => hand_off,
    }
}
