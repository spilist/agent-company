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

    let results = std::thread::scope(|scope| {
        let mut running = Vec::new();
        for host in &contract.hosts {
            let host = host.clone();
            let public = contract.connect_urls[&host].clone();
            let stage = format!("{host} browser origin and session list");
            let peers_stage = if host == contract.board_overlord_host {
                format!("{host} board Overlord peer roster")
            } else {
                format!("{host} peer roster")
            };
            let origin = contract.board_overlord_origin.clone();
            let board_address = contract.board_address.clone();
            let board_origin = contract.board_origin.clone();
            let urls = contract.urls.clone();
            let local_base = contract.local_base.clone();
            let local = contract.local_host.clone();
            let board_host = contract.board_overlord_host.clone();
            running.push(scope.spawn(move || {
                if host == local {
                    if public != local_base {
                        http::public_sessions(&public, &host, &origin, &stage, deadline, true)?;
                        http::public_peers(
                            &public,
                            &host,
                            &board_address,
                            &urls,
                            &peers_stage,
                            deadline,
                            true,
                        )?;
                        if host == board_host {
                            let embed_stage =
                                format!("{host} public terminal embed and frame policy");
                            http::public_embed(
                                &format!("{public}/embed/t/{host}/0"),
                                &board_origin,
                                &embed_stage,
                                deadline,
                                true,
                            )?;
                        }
                    }
                    http::remote_sessions(&local_base, &host, &origin, &stage, deadline)?;
                    http::peers(
                        &local_base,
                        &host,
                        &board_address,
                        &urls,
                        &peers_stage,
                        deadline,
                    )?;
                    if host == board_host {
                        let embed_stage = format!("{host} terminal embed and frame policy");
                        http::board_page(
                            &format!("{local_base}/embed/t/{host}/0"),
                            "frame-ancestors",
                            &board_origin,
                            &embed_stage,
                            deadline,
                        )?;
                    }
                } else {
                    http::remote_sessions(&public, &host, &origin, &stage, deadline)?;
                    http::peers(
                        &public,
                        &host,
                        &board_address,
                        &urls,
                        &peers_stage,
                        deadline,
                    )?;
                    if host == board_host {
                        let embed_stage = format!("{host} terminal embed and frame policy");
                        http::public_embed(
                            &format!("{public}/embed/t/{host}/0"),
                            &board_origin,
                            &embed_stage,
                            deadline,
                            false,
                        )?;
                    }
                }
                Ok(())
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
