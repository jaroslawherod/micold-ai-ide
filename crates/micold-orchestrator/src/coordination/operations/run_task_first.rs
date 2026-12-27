//! Run a task before all others, and put others on hold to make room for it (#2956 FR-015, FR-019).

use micold_core::coordination::board::comes_after;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use super::Asker;
use crate::coordination::board_store::Loaded;
use crate::coordination::holds::{
    first_room, room_value, stored, OrderedBy, FIRST, HOLD, MAX_HELD_AT_ONCE,
};
use crate::coordination::messages::Pointer;
use crate::coordination::queue::{internal, loaded, one_value, refusal, QueueEnv, Sessions};

/// Makes `task` run before all others and puts the tasks of `hold` on hold for it, in one step (FR-019,
/// FR-020). One of `hold` that is over, unknown or on hold already is passed over. **Blocking.**
pub fn run(
    env: &QueueEnv<'_>,
    by: &OrderedBy,
    task: &str,
    hold: &[String],
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    if hold.len() > MAX_HELD_AT_ONCE {
        return Err(refusal(
            "invalid_argument",
            format!("at most {MAX_HELD_AT_ONCE} tasks can be put on hold at once"),
        ));
    }
    if hold.iter().any(|id| id == task) {
        return Err(refusal(
            "invalid_argument",
            "the task that runs first cannot be put on hold for itself",
        ));
    }
    stored(env, |b| {
        by.asker().open(b.task(task))?;
        let item = b.board.item(task);
        let before = |id: &String| item.is_some_and(|i| comes_after(&b.board, i, id));
        if let Some(before) = hold.iter().find(|id| before(id)) {
            let title = b.task(before).map_or("", |t| t.task.title.as_str());
            return Err(refusal(
                "held_dependency",
                format!("the task comes after \"{title}\", which cannot be put on hold for it"),
            ));
        }
        let mut held = Vec::new();
        for id in hold {
            if b.hold(id, by, Some(task), env.now) {
                b.tell_order(id, by, &HOLD, &[], env.now);
                held.push(id.as_str());
            }
        }
        b.run_first(task, by, env.now);
        b.tell_order(task, by, &FIRST, &held, env.now);
        Ok(())
    })
}

/// `run_task_first` of `coordinator` for `task`, and for tasks of its own alone: without `hold` and without room nothing
/// changes, and the answer asks for the choice, which is the user's. **Blocking.**
pub fn with_room(
    env: &QueueEnv<'_>,
    coordinator: &str,
    task: &str,
    hold: Option<&[String]>,
) -> Result<(Value, Vec<Pointer>), CoordinatorCallError> {
    let asker = Asker::Coordinator(coordinator);
    let named = |id: &str| env.queue.get(id).map_err(internal);
    asker.open(named(task)?.as_ref())?;
    for held in hold.unwrap_or_default() {
        asker.named(named(held)?.as_ref())?;
    }
    let room = |loaded: &Loaded| {
        let room = first_room(task, loaded, &Sessions::new())?;
        let mut value = room_value(&room.full, &room.takers, coordinator);
        value["after"] = json!(room.after);
        Ok::<_, CoordinatorCallError>((room.full.is_empty(), value))
    };
    if hold.is_none() {
        let (free, room) = room(&loaded(env)?)?;
        if !free {
            let answer = json!({
                "task": one_value(env, task)?,
                "needs_choice": true,
                "room": room,
                "next": "ask the user which of these tasks to put on hold, then call run_task_first \
                         again with their ids in hold; hold [] marks the task without holding one",
            });
            return Ok((answer, Vec::new()));
        }
    }
    let by = OrderedBy::Coordinator {
        coordinator: coordinator.to_owned(),
    };
    let pointers = run(env, &by, task, hold.unwrap_or_default())?;
    let (_, room) = room(&loaded(env)?)?;
    Ok((
        json!({ "task": one_value(env, task)?, "room": room }),
        pointers,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::{askers, Board};
    use crate::coordination::operations::set_task_after;

    #[test]
    fn a_first_task_holds_the_others_and_never_itself_or_what_it_comes_after() {
        for by in askers() {
            let board = Board::new();
            let env = board.coordination.queue_env();
            let ids = ["one", "two", "three"].map(|title| board.task("c1", title));
            let [first, before, other] = &ids;
            set_task_after::run(&env, "c1", &["p".to_owned()], first, Some(before)).unwrap();
            for (held, code) in [(first, "invalid_argument"), (before, "held_dependency")] {
                let refused = run(&env, &by, first, std::slice::from_ref(held)).unwrap_err();
                assert_eq!(refused.code, code);
            }
            assert!(
                !env.queue.has_first().unwrap(),
                "a refused order changes nothing"
            );
            run(&env, &by, first, std::slice::from_ref(other)).unwrap();
            assert!(env.queue.get(other).unwrap().unwrap().on_hold());
            assert!(env.queue.has_first().unwrap());
        }
    }

    #[test]
    fn a_coordinator_holds_only_tasks_of_its_own_for_it() {
        let board = Board::new();
        let env = board.coordination.queue_env();
        let (mine, theirs) = (board.task("c1", "one"), board.task("c2", "two"));
        let refused = with_room(&env, "c1", &mine, Some(&[theirs])).unwrap_err();
        assert_eq!(refused.code, "unknown_task");
        assert!(!env.queue.has_first().unwrap());
    }
}
