//! Coordination: coordinators, the board and its queue, units of work, messages and the merge gate.

pub mod board;
pub mod briefing;
pub mod child_state;
pub mod cluster_room;
pub mod coordinator;
pub mod coordinator_permissions;
pub mod coordinator_pod;
pub mod feed_history;
pub mod hand_off;
pub mod kanban;
/// A worker that waits for room goes on at its last size (#3079).
pub mod last_size;
pub mod main_ci;
pub mod message;
pub mod placement;
pub mod places;
pub mod pr_monitor;
pub mod project_flow;
pub mod queue;
pub mod role_prompt;
pub mod settings;
pub mod task_flow;
pub mod task_steps;
pub mod turn_lookup;
pub mod unit;
pub mod unit_ladder;
pub mod wake;
pub mod work_order;
pub mod worker_place;
pub mod worker_pod;
pub mod worker_resize;
pub mod worker_settings_view;
pub mod worker_tuning;
