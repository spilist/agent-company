mod client;
mod generated;
mod mention;
#[cfg(unix)]
mod native;
mod pane;
mod store;
mod types;

pub use client::run;
#[cfg(test)]
pub(crate) use mention::NOTICE;
pub(crate) use mention::mentions;
pub(super) use pane::finish;
#[cfg(unix)]
pub use store::{apply, project, read};
pub use types::{Projection, Request};
pub const RULES: &str = generated::RULES;

#[cfg(test)]
mod model_tests;
