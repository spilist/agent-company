use super::{AclEffect, Effect, Result, SetupEffect, VAULT_RECIPE, api, policy};
use crate::workspace::client;
use serde_json::{Value, json};
use std::{env, path::Path};

const HELP: &str =
    "usage: ac tailscale acl propose ENDPOINT CREDENTIAL_FILE THREAD SOURCE SERVICE PORT
       ac tailscale service propose ENDPOINT CREDENTIAL_FILE THREAD SERVICE PORT TAILNET
       ac tailscale url SERVICE PORT TAILNET

acl propose reads the Tailscale policy with the OAuth client in vault (ac/tailscale),
shows the changed lines on a commander decision card, and records a plan that the
workspace applies after the commander selects 적용. If credentials are absent it
opens the first-use decision card with exact OAuth client and vault steps.
service propose opens a board decision with exact steps for defining and serving a
Tailscale Service and prints its fixed URL. url prints https://NAME.TAILNET:PORT/mcp
from service, port and tailnet only.";

pub fn run(args: &[String]) -> Result<()> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--help" | "-h"] => println!("{HELP}"),
        ["url", service, port, tailnet] => {
            let port: u16 = port.parse().map_err(|_| "PORT must be 1..65535")?;
            println!("{}", policy::url(service, port, tailnet)?);
        }
        [
            "acl",
            "propose",
            endpoint,
            credential,
            thread,
            source,
            service,
            port,
        ] => {
            let port: u16 = port.parse().map_err(|_| "PORT must be 1..65535")?;
            propose_acl(
                endpoint,
                Path::new(credential),
                thread,
                source,
                service,
                port,
            )?;
        }
        [
            "service",
            "propose",
            endpoint,
            credential,
            thread,
            service,
            port,
            tailnet,
        ] => {
            let port: u16 = port.parse().map_err(|_| "PORT must be 1..65535")?;
            propose_service(
                endpoint,
                Path::new(credential),
                thread,
                service,
                port,
                tailnet,
            )?;
        }
        _ => return Err(HELP.into()),
    }
    Ok(())
}

fn request_key() -> Result<String> {
    let key = match env::var("AC_TAILSCALE_KEY") {
        Ok(key) => key,
        Err(env::VarError::NotPresent) => {
            let mut bytes = [0u8; 16];
            getrandom::fill(&mut bytes).map_err(|_| "Cannot generate request identity")?;
            format!(
                "ts-{}",
                bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
            )
        }
        Err(error) => return Err(error.into()),
    };
    crate::journal::store::validate_key(&key)?;
    Ok(key)
}

fn ask(
    endpoint: &str,
    credential: &Path,
    thread: &str,
    body: &str,
    options: &[&str],
    grounds: &str,
    effect: Option<&Effect>,
) -> Result<Value> {
    crate::journal::store::validate_key(thread)?;
    let view = client::call(
        endpoint,
        credential,
        &format!("question-context?thread={thread}"),
        None,
    )?;
    let supersede = match view["state"].as_str() {
        Some("stale") => view["id"].as_str().map(str::to_owned),
        _ => None,
    };
    let basis = view
        .get("basis")
        .cloned()
        .ok_or("The conversation has no current basis")?;
    let key = request_key()?;
    let mut command = json!({
        "operation": "question",
        "thread": thread,
        "basis": basis,
        "body": body,
        "options": options,
        "respondent": "commander",
        "affects": [],
        "supersedes": supersede,
        "grounds": grounds,
    });
    if command["supersedes"].is_null() {
        command["alongside"] = json!(true);
    }
    if let Some(effect) = effect {
        command["tailscale"] = serde_json::to_value(effect)?;
    }
    let request = json!({"key": key, "command": command});
    client::json_call(endpoint, credential, "commands", Some(&request))
}

fn propose_acl(
    endpoint: &str,
    credential: &Path,
    thread: &str,
    source: &str,
    service: &str,
    port: u16,
) -> Result<()> {
    policy::validate_source(source)?;
    policy::validate_service(service)?;
    policy::validate_port(port)?;
    let home_value = env::var_os("HOME").ok_or("Missing HOME")?;
    let home = Path::new(&home_value);
    let setup = SetupEffect {
        source: source.to_owned(),
        service: service.to_owned(),
        port,
    };
    let Some(credentials) = api::read_credentials(home)? else {
        return open_setup_card(endpoint, credential, thread, setup, None);
    };
    let token = match api::token(&credentials) {
        Ok(token) => token,
        Err(api::Failure::Refused(message)) => {
            return open_setup_card(endpoint, credential, thread, setup, Some(&message));
        }
        Err(api::Failure::Uncertain(message)) => return Err(message.into()),
    };
    let acl = match api::get_acl(&token) {
        Ok(acl) => acl,
        Err(api::Failure::Refused(message)) => {
            return open_setup_card(endpoint, credential, thread, setup, Some(&message));
        }
        Err(api::Failure::Uncertain(message)) => return Err(message.into()),
    };
    let effect = AclEffect {
        source: source.to_owned(),
        service: service.to_owned(),
        port,
        base_etag: acl.etag,
        preview: None,
    };
    let planned = policy::plan(&acl.policy, &effect)?;
    if !planned.changed {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({"state": "unchanged"}))?
        );
        return Ok(());
    }
    let effect = policy::bind_preview(&acl.policy, effect, &planned)?;
    let preview = effect.preview.as_ref().expect("bound preview");
    let body = preview.summary.clone();
    let grounds = policy::grounds(&preview.diff);
    let shown_diff = preview.diff.clone();
    let receipt = ask(
        endpoint,
        credential,
        thread,
        &body,
        &[policy::APPROVE, policy::LATER],
        &grounds,
        Some(&Effect::Acl(effect)),
    )?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "state": "proposed",
            "question": receipt["result"]["id"],
            "diff": shown_diff,
        }))?
    );
    Ok(())
}

fn open_setup_card(
    endpoint: &str,
    credential: &Path,
    thread: &str,
    setup: SetupEffect,
    detail: Option<&str>,
) -> Result<()> {
    let service = setup.service.clone();
    let port = setup.port;
    let grounds = match detail {
        Some(detail) => format!(
            "{detail}\n\n{}",
            setup_grounds(
                &service,
                port,
                "자격 증명이 거부되었습니다. 아래 단계로 볼트를 다시 채운 뒤 **했다**를 누르세요."
            )
        ),
        None => setup_grounds(
            &service,
            port,
            "접근 규칙을 보드에서 바꾸려면 OAuth 클라이언트가 필요합니다. 아래 단계로 한 번만 만들어 주세요.",
        ),
    };
    let body = if detail.is_some() {
        format!("Tailscale OAuth 자격 증명을 확인해 주세요. `{service}` `tcp:{port}`")
    } else {
        "Tailscale 접근 규칙을 보드에서 바꾸려면 OAuth 클라이언트가 필요합니다. 아래 단계로 한 번만 만들어 주세요.".into()
    };
    let receipt = ask(
        endpoint,
        credential,
        thread,
        &body,
        &[policy::DONE, policy::LATER],
        &grounds,
        Some(&Effect::Setup(setup)),
    )?;
    println!(
        "{}",
        serde_json::to_string_pretty(
            &json!({"state": "needs_oauth", "question": receipt["result"]["id"]})
        )?
    );
    Ok(())
}

fn setup_grounds(service: &str, port: u16, intro: &str) -> String {
    format!(
        "{intro}\n\n\
         1. https://console.tailscale.com/admin/settings/trust-credentials 에서 **Credential → OAuth** 를 엽니다.\n\
         2. scopes: `policy_file`(Write), `devices:posture_attributes`(Write), `devices:core:read`(Read)를 고릅니다.\n\
         3. **Generate credential** 후 Client ID와 Client secret을 복사합니다.\n\
         4. 작업공간 호스트에서 아래를 실행해 붙여 넣습니다. 비밀은 볼트에만 남고 보드·저널·셸 기록에는 남지 않습니다.\n\n\
         ```sh\n\
         {VAULT_RECIPE}\n\
         ```\n\n\
         5. 이 결정에서 **했다**를 누르면 ac가 볼트를 확인하고 `{service}` `tcp:{port}` 접근 규칙 변경 결정을 엽니다. 아직 볼트가 비어 있으면 같은 안내를 다시 남깁니다."
    )
}

fn propose_service(
    endpoint: &str,
    credential: &Path,
    thread: &str,
    service: &str,
    port: u16,
    tailnet: &str,
) -> Result<()> {
    let url = policy::url(service, port, tailnet)?;
    let body = format!("원격 MCP 팜 이름 `{service}`를 설정해 주세요.");
    let grounds = format!(
        "1. https://console.tailscale.com/admin/services 에서 **Define a Service**로 `{service}`를 만들고 endpoint `tcp:{port}`를 넣습니다 (또는 `services` scope를 가진 API로 정의합니다).\n\
         2. 서비스를 맡을 호스트 기기는 태그 기반 신원이어야 합니다. 그 기기를 태그합니다.\n\
         3. 호스트에서 실행합니다:\n\n\
         ```sh\n\
         sudo tailscale serve --bg --service={service} --https={port} --set-path /mcp http://127.0.0.1:4819/mcp\n\
         ```\n\n\
         4. 서비스 호스트 승인이 필요하면 Services 화면에서 승인합니다.\n\
         5. 클라이언트는 기기 이름이 아니라 고정 주소 `{url}`를 씁니다. 맡는 기기를 바꿔도 이 주소는 그대로입니다.\n\
         6. 기존 `tag:grokbot` 접근 규칙은 `ac tailscale acl propose`가 보존한 채 `{service}` 대상 규칙을 더합니다."
    );
    let receipt = ask(
        endpoint,
        credential,
        thread,
        &body,
        &[policy::DONE, policy::LATER],
        &grounds,
        None,
    )?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "state": "proposed",
            "question": receipt["result"]["id"],
            "url": url,
        }))?
    );
    Ok(())
}
