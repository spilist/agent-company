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
    let board_peers = format!(
        "{} board Overlord peer roster",
        contract.board_overlord_host
    );
    if contract.board_overlord_host == *local {
        http::public_reachable(&contract.board_connect_url, &board_peers, deadline)?;
        let public_embed_stage = format!(
            "{} public terminal embed and frame policy",
            contract.board_overlord_host
        );
        http::public_embed(
            &format!(
                "{}/embed/t/{}/0",
                contract.board_connect_url, contract.board_overlord_host
            ),
            &contract.board_origin,
            &public_embed_stage,
            deadline,
        )?;
    }
    let board_overlord_url = if contract.board_overlord_host == *local {
        &contract.local_base
    } else {
        &contract.board_connect_url
    };
    http::peers(
        board_overlord_url,
        &contract.board_overlord_host,
        &contract.board_address,
        &contract.urls,
        &board_peers,
        deadline,
    )?;
    let embed_stage = format!(
        "{} terminal embed and frame policy",
        contract.board_overlord_host
    );
    http::board_page(
        &format!(
            "{}/embed/t/{}/0",
            board_overlord_url, contract.board_overlord_host
        ),
        "frame-ancestors",
        &contract.board_origin,
        &embed_stage,
        deadline,
    )?;

    let results = std::thread::scope(|scope| {
        let mut running = Vec::new();
        for host in &contract.hosts {
            let host = host.clone();
            let public = contract.connect_urls[&host].clone();
            let stage = format!("{host} browser origin and session list");
            let url = if host == *local {
                contract.local_base.clone()
            } else {
                public.clone()
            };
            let peers_stage = format!("{host} peer roster");
            let origin = contract.board_overlord_origin.clone();
            let board_address = contract.board_address.clone();
            let urls = contract.urls.clone();
            running.push(scope.spawn(move || {
                if url != public {
                    http::public_reachable(&public, &stage, deadline)?;
                }
                http::remote_sessions(&url, &host, &origin, &stage, deadline)?;
                http::peers(&url, &host, &board_address, &urls, &peers_stage, deadline)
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
