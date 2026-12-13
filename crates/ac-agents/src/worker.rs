//! Worker-only adapters do not have to implement transcript import or trust editing.
use super::{Start, agent, told};
use std::path::Path;

/// Default interactive shortcuts on a working agent with a reviewed draft.
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub enum Shortcut {
    Enter,
    Tab,
    #[serde(rename = "C-x C-s")]
    CtrlXCtrlS,
}

impl Shortcut {
    pub fn bytes(self) -> &'static str {
        match self {
            Self::Enter => "\r",
            Self::Tab => "\t",
            Self::CtrlXCtrlS => "\x18\x13",
        }
    }
}

/// Missing actions have no qualified shortcut. Never substitute another intent.
#[derive(Clone, Copy, serde::Serialize)]
pub struct Shortcuts {
    pub queue: Option<Shortcut>,
    pub steer: Option<Shortcut>,
}

pub struct Worker {
    pub shortcuts: Shortcuts,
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
        shortcuts: Shortcuts {
            queue: Some(Shortcut::Tab),
            steer: Some(Shortcut::Enter),
        },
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
        shortcuts: Shortcuts {
            queue: Some(Shortcut::Enter),
            steer: Some(Shortcut::CtrlXCtrlS),
        },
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
        shortcuts: Shortcuts {
            queue: None,
            steer: None,
        },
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
        shortcuts: Shortcuts {
            queue: None,
            steer: None,
        },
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
        shortcuts: Shortcuts {
            queue: None,
            steer: None,
        },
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
