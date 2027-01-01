mod agents;
pub mod copy;
pub mod file_lock;
pub mod frontmatter;
pub mod host_output;
pub mod provider;
pub mod runner;
pub mod storage;
pub use agents::*;

pub const WORKER_NAME: &str = "Workspace worker";
pub const WORKER_EMAIL: &str = concat!("worker@", "users.noreply.github.com");

pub fn worker_identity(command: &mut std::process::Command) -> &mut std::process::Command {
    command
        .env("GIT_AUTHOR_NAME", WORKER_NAME)
        .env("GIT_AUTHOR_EMAIL", WORKER_EMAIL)
        .env("GIT_COMMITTER_NAME", WORKER_NAME)
        .env("GIT_COMMITTER_EMAIL", WORKER_EMAIL)
}

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cfg(test)]
#[path = "testing/process.rs"]
pub mod test_process;
