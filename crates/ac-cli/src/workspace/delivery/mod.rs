mod action;
pub(super) mod action_check;
mod fault;
pub(super) mod generated;
mod hook;
mod mention;
mod nudge;
pub(super) mod overlord;
mod panes;
mod render;
mod store;
mod types;
mod unread;

pub(super) use hook::mark;

pub(super) enum Mark<'a> {
    Startup,
    Refresh,
    Dispatch(Option<&'a str>),
}
pub use action::commander_action;
#[cfg(test)]
pub(super) use action::{COMMANDER_ACTION_JUDGE, COMMANDER_ACTION_THRESHOLD};
pub use hook::{ask, hand, replies};
#[cfg(test)]
pub(crate) use mention::NOTICE;
pub(crate) use mention::mentions;
pub use overlord::host;
pub(super) use panes::facts;
pub use panes::{Watch, chosen};
pub(super) use store::{check_report, hosts::reach::reach, main_history};
pub use store::{held, project, tick};
pub use types::Projection;
pub const RULES: &str = generated::RULES;

#[cfg(test)]
mod receipt_facts;

#[cfg(test)]
pub(super) use store::{receipt_fact_selected_ids, selected_ids};
