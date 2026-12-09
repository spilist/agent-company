pub(super) mod generated;
mod mention;
pub(super) mod overlord;
mod render;
mod store;
mod types;

#[cfg(test)]
pub(crate) use mention::NOTICE;
pub(crate) use mention::mentions;
pub use overlord::host;
pub use store::{Watch, project, shown, tick};
pub use types::Projection;
pub const RULES: &str = generated::RULES;
