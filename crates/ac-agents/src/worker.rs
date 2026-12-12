//! Worker-only adapters do not have to implement transcript import or trust editing.
use super::{Start, agent, told};
use std::path::Path;

pub struct Worker {
    pub name: &'static str,
    pub provider: &'static str,
    pub builtin: bool,
    pub profile: &'static str,
    pub identity: &'static str,
    args: &'static [&'static str],
    automatic: &'static [&'static str],
    pub exit: &'static str,
    pub exit_key: bool,
}

pub const WORKERS: &[Worker] = &[
    Worker {
        name: "codex",
        provider: "codex",
        builtin: true,
        profile: ".codex/auth.json",
        identity: "/tokens/account_id",
        args: &[],
        automatic: &[],
        exit: "/exit",
        exit_key: false,
    },
    Worker {
        name: "claude",
        provider: "claude",
        builtin: true,
        profile: ".claude.json",
        identity: "/oauthAccount/accountUuid",
        args: &[],
        automatic: &[],
        exit: "/exit",
        exit_key: false,
    },
    Worker {
        name: "muse",
        provider: "muse",
        builtin: false,
        profile: ".config/muse/auth.json",
        identity: "",
        args: &["--yolo", "--workspace", "{tree}"],
        automatic: &[],
        exit: "/exit",
        exit_key: false,
    },
    Worker {
        name: "opencode",
        provider: "go",
        builtin: false,
        profile: ".local/share/opencode/auth.json",
        identity: "/opencode-go/key",
        args: &["--auto", "--prompt"],
        automatic: &["--model", "opencode-go/kimi-k3"],
        exit: "exit",
        exit_key: false,
    },
    Worker {
        name: "agy",
        provider: "google",
        builtin: true,
        profile: ".gemini/google_accounts.json",
        identity: "/active",
        args: &["--dangerously-skip-permissions", "-i"],
        automatic: &[],
        exit: "C-d",
        exit_key: true,
    },
];

pub fn worker(name: &str) -> Option<&'static Worker> {
    WORKERS.iter().find(|w| w.name == name)
}

impl Worker {
    pub fn start(&self, tree: &Path, prompt: &Path, automatic: bool) -> Start {
        if let Some(native) = agent(self.name) {
            return native.interactive(tree, prompt);
        }
        let mut argv = vec![self.name.into()];
        if automatic {
            argv.extend(self.automatic.iter().map(Into::into));
        }
        argv.extend(self.args.iter().map(|&arg| match arg {
            "{tree}" => tree.as_os_str().into(),
            _ => arg.into(),
        }));
        argv.push(told(prompt));
        Start {
            cwd: tree.into(),
            argv,
            env: &[],
        }
    }
}
