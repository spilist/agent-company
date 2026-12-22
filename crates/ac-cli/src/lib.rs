pub mod company;
pub mod conversations;
pub mod decisions;
pub mod docs;
mod frontmatter;
mod host_output;
pub mod issues;
pub mod journal;
pub mod mutation;
pub mod slots;
mod storage;
pub mod workspace;

#[cfg(test)]
#[path = "testing/lean.rs"]
mod test_lean;

#[cfg(test)]
#[path = "testing/agent_words.rs"]
mod test_agent_words;

#[cfg(test)]
#[path = "testing/io.rs"]
mod test_io;

#[cfg(test)]
#[path = "testing/process.rs"]
mod test_process;
#[cfg(test)]
use test_process as process_support;
