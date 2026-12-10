//! Machine-local consent and ownership for the coding CLI adapters.
use super::{Result, count, root};
use crate::workspace::worker::generated;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Default, Serialize, Deserialize)]
struct State {
    machine: String,
    decisions: BTreeMap<String, Decision>,
}
#[derive(Serialize, Deserialize)]
struct Decision {
    actor: String,
    config: PathBuf,
    at_unix_seconds: u64,
    consented: bool,
    owned: Vec<PathBuf>,
    #[serde(default)]
    history: Vec<PreviousDecision>,
}
#[derive(Serialize, Deserialize)]
struct PreviousDecision {
    actor: String,
    at_unix_seconds: u64,
    consented: bool,
}

fn save(root: &Path, state: &State) -> Result<()> {
    let path = root.join("trust.json");
    let staged = root.join("trust.json.new");
    let mut file = fs::File::create(&staged)?;
    file.write_all(&serde_json::to_vec_pretty(state)?)?;
    file.sync_all()?;
    fs::rename(staged, path)?;
    Ok(())
}
fn ask(prompt: &str) -> Result<String> {
    eprint!("{prompt}");
    io::stderr().flush()?;
    let mut answer = String::new();
    if io::stdin().read_line(&mut answer)? == 0 {
        return Err("No answer; nothing changed".into());
    }
    Ok(answer.trim().to_owned())
}
fn actor() -> Result<String> {
    let name = ask("Who is making this decision? ")?;
    if name.is_empty() || name.len() > 120 || name.chars().any(char::is_control) {
        return Err("Enter the decision maker's name on one line (at most 120 characters)".into());
    }
    Ok(name)
}
fn now() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}
fn machine() -> Result<String> {
    let output = Command::new("hostname").output()?;
    if !output.status.success() {
        return Err("Cannot determine machine hostname".into());
    }
    let hostname = String::from_utf8(output.stdout)?.trim().to_owned();
    if hostname.is_empty() {
        return Err("Machine hostname is empty".into());
    }
    Ok(hostname)
}
fn reconcile(root: &Path, home: &Path, state: &mut State, cli: &str) -> Result<()> {
    let adapter = ac_agents::agent(cli).ok_or("Unknown coding CLI")?;
    if state.decisions[cli].config != adapter.trust_config(home)? {
        return Err(format!("{cli} configuration path changed; use the original environment to reconcile its trust decision").into());
    }
    if state.decisions[cli].consented {
        // Consent covers this machine's slots, including a later increase of AC_SLOT_COUNT.
        for number in 1..=super::generated::maximum_slots() {
            let tree = root.join(number.to_string()).join("tree");
            for path in adapter.trust_paths(&tree) {
                let present = adapter.trust_present(home, &path)?;
                if generated::trust_add(true, present) {
                    adapter.trust_add(home, &path)?;
                    let owned = &mut state.decisions.get_mut(cli).unwrap().owned;
                    if !owned.contains(&path) {
                        owned.push(path);
                    }
                    // Save each completed write. A crash between adapter write and this save leaves
                    // an unowned entry, so revocation never removes someone else's entry.
                    save(root, state)?;
                }
            }
        }
    } else {
        let paths = state.decisions[cli].owned.clone();
        for path in paths {
            if generated::trust_remove(false, true, true) {
                // Adapter checks that the field is still the one we wrote.
                adapter.trust_remove(home, &path)?;
            }
            state
                .decisions
                .get_mut(cli)
                .unwrap()
                .owned
                .retain(|p| p != &path);
            save(root, state)?;
        }
    }
    Ok(())
}

pub(super) fn run(args: &[&str]) -> Result<()> {
    let action = match args {
        ["setup"] => "setup",
        ["grant", cli] if ac_agents::agent(cli).is_some() => "grant",
        ["revoke", cli] if ac_agents::agent(cli).is_some() => "revoke",
        ["status"] => "status",
        _ => {
            return Err(
                "usage: ac slot trust setup|status|grant CLI|revoke CLI (CLI is a registered agent)"
                    .into(),
            );
        }
    };
    let root = root()?;
    fs::create_dir_all(&root)?;
    let root = fs::canonicalize(root)?;
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME is required")?);
    let lock = fs::File::create(root.join("trust.lock"))?;
    lock.lock()?;
    let machine = machine()?;
    let mut state: State = match fs::read(root.join("trust.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => State {
            machine: machine.clone(),
            ..State::default()
        },
        Err(e) => return Err(e.into()),
    };
    if state.machine != machine {
        return Err(
            "Trust record belongs to a different machine; inspect it before proceeding".into(),
        );
    }
    if action == "status" {
        println!("{}", serde_json::to_string_pretty(&state)?);
        return Ok(());
    }
    // Validate the configured count before offering a decision.
    let _ = count()?;
    let choices: Vec<&str> = if action == "setup" {
        ac_agents::ids().collect()
    } else {
        vec![args[1]]
    };
    for cli in choices {
        if action == "setup" && state.decisions.contains_key(cli) {
            reconcile(&root, &home, &mut state, cli)?;
            continue;
        }
        let consented = if action == "revoke" {
            false
        } else {
            let response = ask(&format!(
                "Allow {cli} to trust all ac slot directories and tree folders under {} on {machine}? [y/N] ",
                root.display()
            ))?;
            matches!(response.as_str(), "y" | "Y" | "yes" | "YES")
        };
        let who = actor()?;
        let config = ac_agents::agent(cli).unwrap().trust_config(&home)?;
        if state.decisions.get(cli).is_some_and(|d| d.config != config) {
            return Err(format!("{cli} configuration path changed; use the original environment to reconcile its trust decision").into());
        }
        let (owned, history) = match state.decisions.remove(cli) {
            Some(previous) => {
                let mut history = previous.history;
                history.push(PreviousDecision {
                    actor: previous.actor,
                    at_unix_seconds: previous.at_unix_seconds,
                    consented: previous.consented,
                });
                if history.len() > 100 {
                    history.remove(0);
                }
                (previous.owned, history)
            }
            None => (Vec::new(), Vec::new()),
        };
        state.decisions.insert(
            cli.into(),
            Decision {
                actor: who,
                config,
                at_unix_seconds: now()?,
                consented,
                owned,
                history,
            },
        );
        // Record the decision before any configuration edit.
        save(&root, &state)?;
        reconcile(&root, &home, &mut state, cli)?;
        println!(
            "{cli}: {}",
            if consented {
                "consent recorded"
            } else {
                "consent not granted"
            }
        );
    }
    Ok(())
}
