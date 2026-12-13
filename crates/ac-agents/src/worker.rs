//! Worker-only adapters do not have to implement transcript import or trust editing.
use super::{Start, agent, told};
use std::path::Path;

#[path = "../../../vendor/overlord/src/daemon/input/bindings.rs"]
pub mod bindings;

pub struct Worker {
    pub name: &'static str,
    pub label: &'static str,
    pub provider: &'static str,
    pub profile: &'static str,
    pub identity: &'static str,
    args: &'static [&'static str],
    pub automatic_model: Option<&'static str>,
    pub exit: &'static str,
    pub exit_key: bool,
}

pub const WORKERS: &[Worker] = &[
    Worker {
        name: "codex",
        label: "Codex",
        provider: "codex",
        profile: ".codex/auth.json",
        identity: "/tokens/account_id",
        args: &[],
        automatic_model: None,
        exit: "/exit",
        exit_key: false,
    },
    Worker {
        name: "claude",
        label: "Claude",
        provider: "claude",
        profile: ".claude.json",
        identity: "/oauthAccount/accountUuid",
        args: &[],
        automatic_model: None,
        exit: "/exit",
        exit_key: false,
    },
    Worker {
        name: "muse",
        label: "Muse",
        provider: "muse",
        profile: ".config/muse/auth.json",
        identity: "",
        args: &["--yolo", "--workspace", "{tree}"],
        automatic_model: None,
        exit: "/exit",
        exit_key: false,
    },
    Worker {
        name: "opencode",
        label: "OpenCode",
        provider: "go",
        profile: ".local/share/opencode/auth.json",
        identity: "/opencode-go/key",
        args: &["--auto", "--prompt"],
        automatic_model: Some("opencode-go/kimi-k3"),
        exit: "exit",
        exit_key: false,
    },
    Worker {
        name: "agy",
        label: "agy",
        provider: "google",
        profile: ".gemini/google_accounts.json",
        identity: "/active",
        args: &["--dangerously-skip-permissions", "-i"],
        automatic_model: None,
        exit: "C-d",
        exit_key: true,
    },
];

pub fn worker(name: &str) -> Option<&'static Worker> {
    WORKERS.iter().find(|w| w.name == name)
}

impl Worker {
    pub fn start(&self, tree: &Path, prompt: &Path, model: Option<&str>) -> Start {
        let mut start = if let Some(native) = agent(self.name) {
            native.interactive(tree, prompt)
        } else {
            self.command(tree, prompt)
        };
        if let Some(model) = model {
            start.argv.splice(1..1, ["--model".into(), model.into()]);
        }
        if self.name == "opencode" && model.is_none() {
            start.argv.insert(2, "--standalone".into());
        }
        start
    }

    fn command(&self, tree: &Path, prompt: &Path) -> Start {
        let mut argv = vec![self.name.into()];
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
