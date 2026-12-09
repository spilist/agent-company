pub(super) mod generated;
mod hook;
mod mention;
pub(super) mod overlord;
mod render;
mod store;
mod types;

pub use hook::{ask, hand};
#[cfg(test)]
pub(crate) use mention::NOTICE;
pub(crate) use mention::mentions;
pub use overlord::host;
pub use store::{Watch, chosen, held, project, tick};
pub use types::Projection;
pub const RULES: &str = generated::RULES;
