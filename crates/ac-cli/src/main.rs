use ac_cli::{journal, workspace};
use ac_docs::{company, docs, issues, mutation};
use ac_sessions::{conversations, slots};
use std::{env, process::ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(valid) => ExitCode::from(u8::from(!valid)),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let usage = "usage: ac company|docs|conversations|issues|journal|slot|vault|tailscale|worker|workspace|mutation COMMAND ...\n\n  vault           Manage encrypted deployment settings by repository and destination.\n  tailscale       Propose Tailscale access rules and print fixed farm-name MCP URLs.\n  mutation        Run translated-rule mutation checks in a disposable slot.\n  workspace       Serve browser intake and durable session inboxes.\n  worker          Start one agent session for a task in a work slot and follow it to its report.\n  slot            Claim one of the machine's fixed work slots: a Git worktree and a scratch folder.\n  journal         Trace missions, sorties, evidence and consumer acceptance.\n  company         Describe the company vocabulary and structure.\n  docs            Check document metadata and typed relations.\n  conversations   Preserve agent sessions' messages and hand sessions over.\n  issues          Check drafts and record recoverable GitHub writes.\n\nUse ac COMMAND --help for inputs, effects and recovery instructions.\nExit status: 0 success, 1 rejected checks, 2 unavailable input or an operation error.";
    if args.first().is_some_and(|a| a == "mutation") {
        return mutation::run(&args[1..]).map_err(|e| e.to_string());
    }
    if args.first().is_some_and(|arg| arg == "vault") {
        return workspace::vault::run(&args[1..]).map_err(|error| error.to_string());
    }
    if args.first().is_some_and(|arg| arg == "tailscale") {
        return workspace::tailscale::run(&args[1..])
            .map(|()| true)
            .map_err(|error| error.to_string());
    }
    if args.first().is_some_and(|arg| arg == "workspace") {
        return workspace::run(&args[1..])
            .map(|()| true)
            .map_err(|error| error.to_string());
    }
    if args.first().is_some_and(|arg| arg == "worker") {
        if let Some(fine) = workspace::worker::check(&args[1..]) {
            return fine.map_err(|error| error.to_string());
        }
        return workspace::worker::run(&args[1..])
            .map(|()| true)
            .map_err(|error| error.to_string());
    }
    if args.first().is_some_and(|arg| arg == "slot") {
        return slots::run(&args[1..])
            .map(|()| true)
            .map_err(|error| error.to_string());
    }
    if args.first().is_some_and(|arg| arg == "company") {
        return company::run(&args[1..]);
    }
    if args.first().is_some_and(|arg| arg == "journal") {
        return journal::run(&args[1..])
            .map(|()| true)
            .map_err(|error| error.to_string());
    }
    if args == ["--version"] {
        println!("ac {}", env!("CARGO_PKG_VERSION"));
        return Ok(true);
    }
    if args == ["--help"] || args == ["-h"] {
        println!("{usage}");
        return Ok(true);
    }
    if args.first().is_some_and(|arg| arg == "conversations") {
        return conversations::run(&args[1..], workspace::ask_hook)
            .map_err(|error| error.to_string());
    }
    if args.first().is_some_and(|arg| arg == "issues") {
        return issues::run(&args[1..]).map_err(|error| error.to_string());
    }
    if args.first().is_some_and(|arg| arg == "docs") {
        return docs::run(&args[1..], workspace::look::node_command);
    }
    Err(usage.into())
}
