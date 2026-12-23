mod fault;
pub(super) mod generated;
mod hook;
pub(crate) mod memory;
mod mention;
mod nudge;
pub(super) mod overlord;
mod panes;
mod render;
mod store;
mod types;
mod unread;

pub(super) use hook::mark;

pub(super) enum Mark {
    Startup,
    Refresh,
    Dispatch,
}
pub(crate) use fault::{RECEIPT, replay};
pub use hook::{ask, hand, replies};
#[cfg(test)]
pub(crate) use mention::NOTICE;
pub(crate) use mention::mentions;
pub use overlord::host;
pub(super) use panes::facts;
pub use panes::{Watch, chosen};
pub(super) use store::{Backlog, check_report, hosts::reach::reach, main_history};
pub use store::{Only, held, of_session, project, started, stopped_refreshed, tick};
pub(super) use store::{Within, pending_for};
pub(super) use types::Pending;
pub use types::{Observation, Projection};
pub const RULES: &str = generated::RULES;

#[cfg(test)]
mod receipt_facts;

#[cfg(test)]
pub(super) use store::{receipt_fact_selected_ids, selected_ids};
