use super::*;
use crate::workspace::landing;

pub fn check(args: &[String]) -> Option<Result<bool>> {
    let [command, store, flag] = args else {
        return None;
    };
    (command == "integrations" && flag == "--check")
        .then(|| landing::retire::check(Path::new(store)))
}

pub fn run(args: &[String]) -> Result<()> {
    if args.first().map(String::as_str) == Some("reviewer") {
        return super::reviewer::run(&args[1..]);
    }
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let standing = match args.as_slice() {
        ["list"] => rotation::inventory(),
        ["install-pi"] => pi_setup::install()?,
        ["shortcut", host, cwd, session, intent @ ("queue" | "steer")] => {
            shortcut::run(host, cwd, session, intent)?
        }
        ["start", store, endpoint, key, name, task, agent, target] => start(
            Path::new(store),
            endpoint,
            [key, name, task, agent, target],
            false,
            None,
            &[],
        )
        .map_err(|failure| failure.message)?,
        ["start", store, endpoint, key, name, task, target] => start(
            Path::new(store),
            endpoint,
            [key, name, task, "", target],
            false,
            None,
            &[],
        )
        .map_err(|failure| failure.message)?,
        ["pass", store, endpoint, key, name] => {
            sweep::sweep_ended(endpoint, Path::new(key), Path::new(store));
            pass(Path::new(store), endpoint, key, name)?
        }
        ["cron", state, endpoint, key, repository, clis @ ..] if clis.len() <= 1 => {
            let named: Vec<_> = clis.first().map_or_else(
                || {
                    ac_agents::worker::TURNS
                        .iter()
                        .map(|(name, _)| *name)
                        .collect()
                },
                |list| list.split(',').collect(),
            );
            let limits = cron::Limits {
                wall: std::time::Duration::from_secs(4 * 3600),
                stall: std::time::Duration::from_secs(1800),
            };
            cron::tick(
                Path::new(state),
                endpoint,
                Path::new(key),
                Path::new(repository),
                &named,
                &limits,
            )?
        }
        ["cron-supervise", group, args @ ..] if !args.is_empty() => {
            return cron_recovery::supervise(Path::new(group), args);
        }
        ["enter", name] => return enter(name),
        ["review", pr, head] => landing::manual::review(pr.parse()?, head)?,
        ["screens", merge] => landing::screens::capture(merge)?,
        ["land", endpoint, key, task, pr, mode, options @ ..] => {
            landing::manual::land(endpoint, Path::new(key), task, pr.parse()?, mode, options)?
        }
        ["offer", provider, capabilities @ ..] => machines::pull::offer(provider, capabilities)?,
        ["pull", store, endpoint, key, "--host", host] => {
            machines::host::serve(Path::new(store), endpoint, Path::new(key), host)?
        }
        ["peer", store, endpoint, target, "--", command @ ..] if !command.is_empty() => {
            machines::peer::tick(Path::new(store), endpoint, target, command)?
        }
        ["pull", store, endpoint, key, session] => {
            machines::pull::pull(Path::new(store), endpoint, Path::new(key), session)?
        }
        ["survey"] => serde_json::to_value(machines::survey(&base()?)?.0)?,
        ["merged"] => landing::manual::merged()?,
        ["integrations", store] => landing::retire::integrations(Path::new(store))?,
        ["--help" | "-h"] => {
            println!("{HELP}");
            return Ok(());
        }
        _ => return Err(HELP.into()),
    };
    println!("{}", serde_json::to_string_pretty(&standing)?);
    match standing["act"] == "look" {
        true => Err(standing["says"].as_str().unwrap_or_default().into()),
        false => Ok(()),
    }
}
