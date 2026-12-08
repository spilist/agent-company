mod client;
mod generated;
#[cfg(unix)]
mod native;
mod pane;
mod store;
mod types;

pub use client::run;
pub(super) use pane::finish;
#[cfg(unix)]
pub use store::{apply, project, read};
pub use types::{Projection, Request};
pub const RULES: &str = generated::RULES;

#[cfg(test)]
mod model_tests;
