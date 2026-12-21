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
         4. 작업공간 호스트에서 아래 한 줄만 실행하세요(bash·zsh 모두 동일). 이름별로 값을 물으면 화면에 보이지 않게 입력하고, 비밀은 볼트에만 남고 보드·저널·셸 기록에는 남지 않습니다.\n\n\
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
    let takeover = include_str!("../../../../../docs/Install.md")
        .split_once("<!-- service-takeover -->")
        .and_then(|(_, steps)| steps.split_once("<!-- /service-takeover -->"))
        .ok_or("Missing service takeover steps in Install.md")?
        .0
        .trim()
        .replace('\n', "\n   ")
        .replace("svc:ac", service)
        .replace("--https=10000", &format!("--https={port}"))
        .replace("https://ac.TAILNET:10000/mcp", &url);
    let grounds = format!(
        "1. https://console.tailscale.com/admin/services 에서 **Define a Service**로 `{service}`를 만들고 endpoint `tcp:{port}`를 넣습니다 (또는 `services` scope를 가진 API로 정의합니다).\n\
         2. 후보 기기에 이미 승인된 태그를 붙여 신원을 준비합니다(태그만으로는 핸들러를 게시하지 않습니다). 다른 기기에서 컨트롤러에 닿을 때는 `ENDPOINT`가 그 컨트롤러의 HTTPS 테일넷 주소여야 하고 기존 승인 경로가 있어야 합니다. 후보 호스트에서 MCP 입구를 실행합니다: `ac workspace mcp-http 127.0.0.1:4819 TOKEN_FILE ENDPOINT SESSION_CREDENTIAL THREAD read|write`. 이어받을 때도 같은 `TOKEN_FILE` 내용, 같은 세션 자격 증명, 같은 `AC_WORKSPACE_ENDPOINT`·`AC_MCP_THREAD`·`AC_MCP_MODE`를 써야 합니다. 토큰 파일이 없으면 새 토큰이 만들어져 기존 클라이언트가 401을 받습니다. 토큰·자격 증명 준비는 운영자/사령관의 승인된 비밀 경로가 필요하며 에이전트가 복사하지 않습니다.\n\
         3. 후보 호스트에서 클라이언트의 기대 토큰 파일·THREAD·MODE·세션으로 `ac workspace mcp-check 127.0.0.1:4819 EXPECTED_TOKEN_FILE THREAD read|write EXPECTED_SESSION`을 실행해 통과하기 전에는 `tailscale serve`로 핸들러를 게시하거나 호스트를 승인하지 않습니다. 통과한 뒤 호스트에서 실행합니다:\n\n\
         ```sh\n\
         sudo tailscale serve --bg --service={service} --https={port} --set-path /mcp http://127.0.0.1:4819/mcp\n\
         ```\n\n\
         이 tailnet이 자동 승인을 쓰지 않으면 Services 화면에서 대기 중인 광고를 서비스 호스트로 승인합니다.\n\
         4. 기기를 교체할 때는 아래 순서로 진행합니다. 고정 주소 검사는 실행한 호스트의 경로만 확인합니다. 구성만으로 접속을 주장하지 않습니다.\n\n\
         \x20  {takeover}\n\n\
         5. workspace controller/journal은 하나만 써야 합니다. 복사한 store를 다른 제공 기기에 두지 말고, 토큰 회전·제거는 모든 제공 기기와 옛 기기 이름 핸들러에 함께 적용합니다. 클라이언트는 고정 주소 `{url}`를 쓰므로 맡는 기기가 바뀌어도 주소는 그대로입니다.\n\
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
