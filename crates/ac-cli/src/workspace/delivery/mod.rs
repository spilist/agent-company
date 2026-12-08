mod client;
mod generated;
#[cfg(unix)]
mod native;
mod pane;
mod store;
mod types;

pub use client::run;
#[cfg(unix)]
pub(super) use pane::run as run_command;
pub use store::{apply, project, read};
pub use types::{Projection, Request};
pub const RULES: &str = generated::RULES;

#[cfg(test)]
mod tests;
