use super::{
    config, http,
    types::{CheckError, ContractResult, Failure, Options},
};
use std::time::Duration;

fn endpoint_host(endpoint: &str) -> &str {
    endpoint
        .split("://")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .unwrap_or("board")
}

pub(super) fn check(options: &Options) -> ContractResult<String> {
    let settings = config::read_required(&options.settings)?;
    let overlord = config::read_optional(&options.overlord_config)?;
    if !config::enabled(&settings, &overlord) {
        return Ok("terminals are not enabled on this machine".into());
    }
    let contract = config::load(
        &options.endpoint,
        &settings,
        &overlord,
        options.allow_http,
        &options.peer_map,
    )?;
    routes(&contract)
}

pub(super) fn routes(contract: &config::Contract) -> ContractResult<String> {
    let deadline = http::Deadline::after(Duration::from_secs(8));
    let local = &contract.local_host;
    let local_stage = format!("{local} local session list");
    http::local_sessions(&contract.local_base, local, &local_stage, deadline)?;
    let local_peers = format!("{local} local Overlord identity and peers");
    http::peers(
        &contract.local_base,
        local,
        &contract.board_address,
        &contract.urls,
        &local_peers,
        deadline,
    )?;

    let board_host = endpoint_host(&contract.endpoint);
    let board_stage = format!("{board_host} board frame policy");
    http::board_page(
        &contract.board_address,
        "frame-src",
        &contract.board_overlord,
        &board_stage,
        deadline,
    )?;

    let board = &contract.board_overlord_host;
    let board_url = &contract.board_connect_url;
    let peer_urls = &contract.connect_urls;
    let same_host = board == local;
    let board_peers = format!("{board} board Overlord peer roster");
    let embed = format!("{board} terminal embed and frame policy");
    if same_host {
        http::board_page(
            &format!("{}/embed/t/{board}/0", contract.local_base),
            "frame-ancestors",
            &contract.board_origin,
            &embed,
            deadline,
        )?;
    }
    if !same_host || board_url != &contract.local_base {
        let stage = if same_host {
            format!("{board} public terminal embed and frame policy")
        } else {
            embed
        };
        http::public_embed(
            &format!("{board_url}/embed/t/{board}/0"),
            &contract.board_origin,
            &stage,
            deadline,
            same_host,
        )?;
        if board_url != &peer_urls[board] {
            http::public_peers(
                board_url,
                board,
                &contract.board_address,
                &contract.urls,
                &board_peers,
                deadline,
                same_host,
            )?;
        }
    }
    let c = contract;
    let results = std::thread::scope(|scope| {
        let mut running = Vec::new();
        for host in &c.hosts {
            let public = &peer_urls[host];
            let stage = format!("{host} browser origin and session list");
            let peers_stage = if host == board && public == board_url {
                board_peers.clone()
            } else {
                format!("{host} peer roster")
            };
            running.push(scope.spawn(move || {
                let origin = &c.board_overlord_origin;
                if host == local {
                    http::remote_sessions(
                        &c.local_base,
                        host,
                        origin,
                        &c.commander_login,
                        &stage,
                        deadline,
                    )?;
                    if public == &c.local_base {
                        return Ok(());
                    }
                }
                http::public_sessions(
                    public,
                    host,
                    origin,
                    &c.commander_login,
                    &stage,
                    deadline,
                    host == local,
                )?;
                http::public_peers(
                    public,
                    host,
                    &c.board_address,
                    &c.urls,
                    &peers_stage,
                    deadline,
                    host == local,
                )
            }));
        }
        running
            .into_iter()
            .map(|task| {
                task.join().unwrap_or_else(|_| {
                    Err(CheckError::new(
                        Failure::Unknown,
                        "terminal host probe panicked",
                    ))
                })
            })
            .collect::<Vec<_>>()
    });
    let mut unknown = None;
    for result in results {
        match result {
            Ok(()) => {}
            Err(error) if error.failure == Failure::Mismatch => return Err(error),
            Err(error) => {
                unknown.get_or_insert(error);
            }
        }
    }
    if let Some(error) = unknown {
        return Err(error);
    }
    Ok(format!(
        "board and terminal routes checked for {}",
        contract.hosts.join(" ")
    ))
}
