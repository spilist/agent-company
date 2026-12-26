pub mod company;
pub mod conversations;
pub mod decisions;
pub mod docs;
pub mod issues;
pub mod journal;
pub mod mutation;
pub mod slots;
pub mod workspace;

use ac_agents::{frontmatter, host_output, storage};

#[cfg(test)]
#[path = "../../ac-agents/src/testing/lean.rs"]
mod test_lean;

#[cfg(test)]
#[path = "host_output/audit_tests.rs"]
mod audit_tests;

#[cfg(test)]
#[path = "testing/agent_words.rs"]
mod test_agent_words;

#[cfg(test)]
#[path = "testing/io.rs"]
mod test_io;

#[cfg(test)]
#[path = "../../ac-agents/src/testing/process.rs"]
mod test_process;
#[cfg(test)]
use test_process as process_support;
