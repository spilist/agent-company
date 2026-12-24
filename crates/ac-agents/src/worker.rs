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
    pub profile_arg: Option<&'static str>,
    args: &'static [&'static str],
    pub exit: &'static str,
    pub exit_key: bool,
}

pub const ARRIVAL_PROVIDERS: [&str; 5] = ["codex", "claude", "pi", "opencode", "agy"];

pub const WORKERS: &[Worker] = &[
    Worker {
        name: "pi",
        label: "Pi",
        provider: "opengateway",
        profile: ".pi/agent/models.json",
        identity: "",
        profile_arg: None,
        args: &[
            "--no-approve",
            "--no-extensions",
            "--no-skills",
            "--no-prompt-templates",
            "--no-themes",
            "--no-context-files",
            "--no-mcp",
            "--provider",
            "opengateway",
        ],
        exit: "C-d",
        exit_key: true,
    },
    Worker {
        name: "codex",
        label: "Codex",
        provider: "codex",
        profile: ".codex/auth.json",
        identity: "/tokens/account_id",
        profile_arg: Some("--profile"),
        args: &[],
        exit: "/exit",
        exit_key: false,
    },
    Worker {
        name: "claude",
        label: "Claude",
        provider: "claude",
        profile: ".claude.json",
        identity: "/oauthAccount/accountUuid",
        profile_arg: None,
        args: &[],
        exit: "/exit",
        exit_key: false,
    },
    Worker {
        name: "muse",
        label: "Muse",
        provider: "muse",
        profile: ".config/muse/auth.json",
        identity: "",
        profile_arg: None,
        args: &["--yolo", "--workspace", "{tree}"],
        exit: "/exit",
        exit_key: false,
    },
    Worker {
        name: "opencode",
        label: "OpenCode",
        provider: "go",
        profile: ".local/share/opencode/auth.json",
        identity: "/opencode-go/key",
        profile_arg: None,
        args: &["--auto", "--prompt"],
        exit: "exit",
        exit_key: false,
    },
    Worker {
        name: "agy",
        label: "agy",
        provider: "google",
        profile: ".gemini/antigravity-cli/antigravity-oauth-token-unified",
        identity: "/id_token_email",
        profile_arg: None,
        args: &["--dangerously-skip-permissions", "-i"],
        exit: "C-d",
        exit_key: true,
    },
];

pub fn worker(name: &str) -> Option<&'static Worker> {
    WORKERS.iter().find(|w| w.name == name)
}

impl Worker {
    pub fn delivery_supported(&self, database_login: Option<bool>, model: Option<&str>) -> bool {
        if self.name == "pi" {
            return true;
        }
        self.name != "opencode"
            || match database_login {
                Some(database) => database,
                None => model.is_none(),
            }
    }

    pub fn start(
        &self,
        tree: &Path,
        prompt: &Path,
        model: Option<&str>,
        profile: Option<&str>,
    ) -> Start {
        let mut start = if let Some(native) = agent(self.name) {
            native.interactive(tree, prompt)
        } else {
            self.command(tree, prompt)
        };
        if let (Some(flag), Some(profile)) = (self.profile_arg, profile) {
            start.argv.splice(1..1, [flag.into(), profile.into()]);
        }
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

pub struct Turn {
    pub name: &'static str,
    pub argv: &'static [&'static str],
    pub prompt_flag: Option<&'static str>,
    pub env: &'static [(&'static str, &'static str)],
    pub refused: &'static [&'static str],
    pub credits: bool,
}

const DEFAULT_REFUSED: &[&str] = &[
    "usage limit reached",
    "usage limit exceeded",
    "hit your usage limit",
    "usage_limit_reached",
];

pub const TURNS: &[Turn] = &[
    Turn {
        name: "codex",
        argv: &[
            "codex",
            "exec",
            "--json",
            "--dangerously-bypass-approvals-and-sandbox",
        ],
        prompt_flag: None,
        env: &[],
        refused: DEFAULT_REFUSED,
        credits: false,
    },
    Turn {
        name: "claude",
        argv: &[
            "claude",
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--dangerously-skip-permissions",
        ],
        prompt_flag: None,
        env: &[],
        refused: DEFAULT_REFUSED,
        credits: false,
    },
    Turn {
        name: "agy",
        argv: &[
            "agy",
            "--output-format",
            "stream-json",
            "--dangerously-skip-permissions",
        ],
        prompt_flag: Some("-p"),
        env: &[("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1")],
        refused: &["usage limit reached"],
        credits: false,
    },
    Turn {
        name: "pi",
        argv: &[
            "pi",
            "-p",
            "--mode",
            "json",
            "--no-approve",
            "--no-extensions",
            "--no-skills",
            "--no-prompt-templates",
            "--no-themes",
            "--no-context-files",
            "--no-mcp",
            "--provider",
            "opengateway",
        ],
        prompt_flag: None,
        env: &[("AC_WORKER_PI", "1")],
        refused: &["insufficient balance", "insufficient_balance"],
        credits: true,
    },
];

pub fn turn(name: &str) -> Option<&'static Turn> {
    TURNS.iter().find(|turn| turn.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opencode_delivery_requires_standalone_start_mode() {
        let opencode = worker("opencode").unwrap();
        assert!(opencode.delivery_supported(Some(true), Some("opencode/free")));
        assert!(opencode.delivery_supported(Some(true), None));
        assert!(opencode.delivery_supported(None, None));
        assert!(!opencode.delivery_supported(Some(false), Some("opencode/free")));
        assert!(!opencode.delivery_supported(Some(false), None));
        assert!(!opencode.delivery_supported(None, Some("opencode/free")));
        assert!(
            worker("codex")
                .unwrap()
                .delivery_supported(None, Some("gpt"))
        );
    }
}
