mod agents;
pub mod copy;
pub mod frontmatter;
pub mod host_output;
pub mod provider;
pub mod storage;
pub use agents::*;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
