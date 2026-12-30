//! A worker that waits for room goes on at its last size (#3079, data-model.md): what its row holds
//! about that, the choice, and how it ends. Pure; [`super::worker_pod::step`] asks [`settle`] last.

use serde::{Deserialize, Serialize};

use super::worker_place::PodAt;
use super::worker_pod::{
    Change, Effect, InstanceSeen, Seen, Stepped, WorkerCause, WorkerRecord, WorkerState,
};
use super::worker_resize::{Counted, Resize, Size, SizesSeen};
use crate::platform::client_api::messages::{LastSizeStage, LastSizeView, PodSize};

/// What the row holds about the last size of its worker.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastSize {
    /// The last size while the worker waits; `None` when it cannot be read any more.
    pub size: Option<Size>,
    /// Its last failure is a kill for want of memory under at most this size.
    pub out_of_memory: bool,
    /// The size in force, which found no room.
    pub waits_for: Option<Size>,
    /// The last choice made.
    pub choice: Option<Choice>,
}

/// A user's choice to go on at the last size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    /// The user's name.
    pub by: String,
    /// Unix seconds.
    pub at: i64,
    /// The last size.
    pub size: Size,
    /// The size in force then, which found no room.
    pub in_force: Size,
    /// The limits that the refusing quota counted.
    pub counted: Counted,
    /// How far it got.
    pub stage: Stage,
    /// Whether the instance may still be told to keep its last size.
    pub flag_may_be_set: bool,
    /// Unix seconds; when it ended, `None` while it is under way.
    #[serde(default)]
    pub ended_at: Option<i64>,
}

/// How long after a choice ended a patch of the flag can still land: more than the API server gives
/// a request.
pub const FLAG_SETTLES_SECS: i64 = 120;

/// How far a choice got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Its pod of the last size is on its way.
    Asked,
    /// It is back in one.
    Back,
    /// Its larger pod got a node before that.
    HadRoom,
    /// There is nothing to go on at it for any more.
    Over,
    /// The cluster definitely did not take it.
    NotStored,
}

impl WorkerRecord {
    /// The choice that is under way.
    #[must_use]
    pub fn choosing(&self) -> Option<&Choice> {
        let choice = self.last_size.as_ref()?.choice.as_ref()?;
        (choice.stage == Stage::Asked).then_some(choice)
    }

    /// Whether its instance may still be told to keep its last size, so it is looked at.
    #[must_use]
    pub fn flag_may_be_set(&self) -> bool {
        let choice = self
            .last_size
            .as_ref()
            .and_then(|last| last.choice.as_ref());
        choice.is_some_and(|choice| choice.flag_may_be_set)
    }

    /// The row once the user `by` chose its last size, with the size `in_force` and the limits
    /// `counted` by what refused it; `None` while it does not wait or its last size is not known.
    #[must_use]
    pub fn chosen(&self, by: &str, now: i64, in_force: Size, counted: Counted) -> Option<Self> {
        if !self.waits_for_room() || self.pod != PodAt::Present || self.choosing().is_some() {
            return None;
        }
        let size = self.last_size.as_ref()?.size?;
        let choice = Choice {
            by: by.to_owned(),
            at: now,
            size,
            in_force,
            counted,
            stage: Stage::Asked,
            flag_may_be_set: true,
            ended_at: None,
        };
        Some(Self {
            state: WorkerState::Running,
            cause: None,
            cause_detail: None,
            resize: Resize::Starting,
            resize_memory: Some(size.memory()),
            resize_cpu: Some(size.cpu_limit()),
            unlinked_since: Some(now),
            online_at: None,
            last_size: self.last_size.clone().map(|last| LastSize {
                choice: Some(choice),
                ..last
            }),
            updated_at: now,
            ..self.clone()
        })
    }

    /// The row once the cluster definitely did not take the choice: it waits as before. `None`
    /// when no choice is under way.
    #[must_use]
    pub fn not_stored(&self, now: i64) -> Option<Self> {
        let choice = self.choosing()?.clone();
        // One closed or discarded since the choice only ends it: there is nothing to wait for.
        let has_work = matches!(self.state, WorkerState::Running | WorkerState::Unreachable);
        if !has_work || self.pod != PodAt::Present || self.over.is_some() {
            let mut row = Self {
                updated_at: now,
                ..self.clone()
            };
            row.end_choice(Stage::NotStored, now);
            return Some(row);
        }
        let words = format!(
            "{}, {} CPU",
            choice.in_force.room(choice.counted),
            choice.in_force.cpu(choice.counted)
        );
        let mut row = WorkerRecord {
            state: WorkerState::Unreachable,
            resize: Resize::WaitingForRoom,
            resize_memory: Some(choice.in_force.room(choice.counted)),
            resize_cpu: Some(choice.in_force.cpu(choice.counted)),
            updated_at: now,
            ..self.with_cause(WorkerCause::WaitingForRoom, Some(words))
        };
        row.end_choice(Stage::NotStored, now);
        Some(row)
    }

    fn end_choice(&mut self, stage: Stage, now: i64) {
        if let Some(choice) = self.last_size.as_mut().and_then(|l| l.choice.as_mut()) {
            (choice.stage, choice.ended_at) = (stage, Some(now));
        }
    }
}

/// Whether a kill for want of memory at `killed_at` starts nothing under the memory limit
/// `limit_mib`, because `choice` was made after it (FR-013). A kill after the choice, and a limit
/// above the one at the choice, count again.
#[must_use]
pub fn spares(choice: &Choice, killed_at: i64, limit_mib: u64) -> bool {
    choice.stage != Stage::NotStored
        && killed_at <= choice.at
        && limit_mib <= choice.in_force.memory_mib
}

impl WorkerRecord {
    /// [`spares`] by the choice that this row holds.
    #[must_use]
    pub fn spares_kill(&self, killed_at: i64, limit_mib: u64) -> bool {
        let choice = self
            .last_size
            .as_ref()
            .and_then(|last| last.choice.as_ref());
        choice.is_some_and(|choice| spares(choice, killed_at, limit_mib))
    }
}

fn quantities(size: Size) -> PodSize {
    let request = Counted::default();
    PodSize {
        memory: size.memory(),
        memory_request: size.room(request),
        cpu: size.cpu_limit(),
        cpu_request: size.cpu(request),
    }
}

/// What a user sees of the last size of `row`: the wait and the offer, or the choice under way.
#[must_use]
pub fn view(row: &WorkerRecord) -> Option<LastSizeView> {
    let last = row.last_size.as_ref()?;
    let stage = last.choice.as_ref().map(|choice| choice.stage);
    if row.waits_for_room() {
        return Some(LastSizeView {
            stage: LastSizeStage::Waits,
            size: last.size.map(quantities),
            waits_for: last.waits_for.map(quantities),
            not_stored: stage == Some(Stage::NotStored),
            out_of_memory: last.out_of_memory,
            can_choose: last.size.is_some() && row.pod == PodAt::Present,
        });
    }
    let choice = last.choice.as_ref()?;
    let stage = match choice.stage {
        Stage::Asked => LastSizeStage::Starting,
        // Until it is back: the absence is still the one that the choice was made in.
        Stage::HadRoom if row.unlinked_since == Some(choice.at) => LastSizeStage::HadRoom,
        _ => return None,
    };
    Some(LastSizeView {
        stage,
        size: Some(quantities(choice.size)),
        waits_for: None,
        not_stored: false,
        out_of_memory: last.out_of_memory,
        can_choose: false,
    })
}

/// What a worker that waits for room keeps: the size of its last pod, and the choice made before.
pub(super) fn waits(record: &WorkerRecord, seen: &Seen) -> Option<LastSize> {
    let size = seen.sizes.as_ref().and_then(|sizes| sizes.applied);
    let killed_here = seen.sizes.as_ref().and_then(|sizes| sizes.end);
    let killed = seen.killed_mib.or_else(|| {
        killed_here
            .filter(|end| end.out_of_memory)
            .and(size.map(|size| size.memory_mib))
    });
    Some(LastSize {
        size,
        out_of_memory: matches!((killed, size), (Some(killed), Some(size)) if killed <= size.memory_mib),
        // What the next pod asks for; the value in force is not read for a row that already waits.
        waits_for: seen
            .sizes
            .as_ref()
            .and_then(|sizes| sizes.wanted.or(sizes.in_force))
            .or_else(|| record.last_size.as_ref().and_then(|last| last.waits_for)),
        // A new wait says nothing of a choice that an earlier one did not store.
        choice: record
            .last_size
            .as_ref()
            .and_then(|l| l.choice.clone())
            .filter(|choice| {
                record.waits_for_room()
                    || choice.stage != Stage::NotStored
                    || choice.flag_may_be_set
            }),
    })
}

/// The choice of `stepped`, a step of `record` for what was `seen`: how it ends, and what the
/// instance is told.
pub(super) fn settle(stepped: &mut Stepped, seen: &Seen) {
    let came_back = matches!(stepped.change, Some(Change::Back { .. }));
    let row = &mut stepped.record;
    if let Some(choice) = row.choosing().cloned() {
        if let Some(stage) = ends(row, &choice, seen.sizes.as_ref(), came_back) {
            row.end_choice(stage, seen.now);
        }
    }
    let asked = row.choosing().is_some();
    if row.instance.is_none() || !row.flag_may_be_set() && !asked {
        return;
    }
    let gone = matches!(seen.instance, Some(InstanceSeen::Absent));
    let flag = if gone {
        Some(false)
    } else {
        seen.sizes.as_ref().and_then(|sizes| sizes.keeps_last)
    };
    match (asked, flag) {
        (true, Some(false)) => stepped.effects.push(Effect::KeepLastSize),
        (false, Some(true)) => stepped.effects.push(Effect::DropLastSize),
        (false, Some(false)) => {
            if let Some(choice) = row.last_size.as_mut().and_then(|l| l.choice.as_mut()) {
                // A patch still on its way would set it again, with nothing left to take it back.
                let late = choice
                    .ended_at
                    .is_some_and(|at| seen.now - at < FLAG_SETTLES_SECS);
                choice.flag_may_be_set = late && !gone;
            }
        }
        _ => {}
    }
}

/// The stage that `choice` ends at now, if it does. A pod that failed or was evicted ends nothing:
/// the next one has the last size, too.
fn ends(
    row: &WorkerRecord,
    choice: &Choice,
    sizes: Option<&SizesSeen>,
    came_back: bool,
) -> Option<Stage> {
    let has_work = matches!(row.state, WorkerState::Running | WorkerState::Unreachable);
    if !has_work || row.pod != PodAt::Present || row.over.is_some() {
        return Some(Stage::Over);
    }
    // Judged before the link: its larger pod got a node before the listener saw the flag.
    let every = Counted {
        memory: true,
        cpu: true,
    };
    let larger = sizes
        .filter(|sizes| sizes.bound)
        .and_then(|sizes| sizes.applied)
        .is_some_and(|pod| pod.asks_more_than(choice.size, every));
    if larger {
        return Some(Stage::HadRoom);
    }
    if came_back {
        return Some(Stage::Back);
    }
    let in_force = sizes.and_then(|sizes| sizes.in_force)?;
    (!in_force.asks_more_than(choice.size, choice.counted)).then_some(Stage::Over)
}
