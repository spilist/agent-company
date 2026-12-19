use super::{Action, Candidate, MAX_ATTEMPTS, PlanStatus, followup, key};
use crate::workspace::tailscale::{AclEffect, Result, api, policy, repair_hint};
use std::{env, path::Path, time::Duration};

pub(super) const IDLE_DELAY: Duration = Duration::from_secs(60);

pub(super) fn retry_or_fail(attempts: u32, message: String) -> Action {
    let next = attempts + 1;
    if next >= MAX_ATTEMPTS {
        Action::Set {
            status: PlanStatus::Failed,
            attempts: next,
            comment: Some(format!(
                "Tailscale API 결과를 확인하지 못했습니다 ({message}). 이전 갱신이 적용됐을 수 있으니 Tailscale 정책을 확인한 뒤 다시 요청해 주세요."
            )),
        }
    } else {
        Action::Retry { attempts: next }
    }
}

pub(super) fn conflict_action(
    candidate: &Candidate,
    acl: &api::Acl,
    source: &str,
    service: &str,
    port: u16,
) -> Result<Action> {
    fresh_action(
        candidate,
        acl,
        source,
        service,
        port,
        "다른 변경이 먼저 적용되어 정책을 덮어쓰지 않았습니다. 새 변경을 계산해 새 결정 `{question}`를 열었습니다.",
    )
}

pub(super) fn fresh_action(
    candidate: &Candidate,
    acl: &api::Acl,
    source: &str,
    service: &str,
    port: u16,
    comment: &str,
) -> Result<Action> {
    let old = candidate.question.as_str();
    let effect = AclEffect {
        source: source.to_owned(),
        service: service.to_owned(),
        port,
        base_etag: acl.etag.clone(),
        preview: None,
    };
    let planned = policy::plan(&acl.policy, &effect)?;
    let effect = policy::bind_preview(&acl.policy, effect, &planned)?;
    let new_key = key(
        "ts-acl",
        &[old, &acl.etag, source, service, &port.to_string()],
    );
    Ok(followup(
        old,
        PlanStatus::Conflict,
        comment.replace("{question}", &new_key),
        effect,
    ))
}

pub(super) fn reconcile_legacy(candidate: &Candidate, effect: &AclEffect) -> Result<Action> {
    let home_value = env::var_os("HOME").ok_or("Missing HOME")?;
    let home = Path::new(&home_value);
    let Some(credentials) = api::read_credentials(home)? else {
        return Ok(Action::Set {
            status: PlanStatus::Failed,
            attempts: candidate.plan.attempts,
            comment: Some(format!(
                "볼트에 Tailscale OAuth 자격 증명이 없어 이전 승인 결과를 확인하지 못했습니다. 정책은 바꾸지 않았습니다.\n\n{}",
                repair_hint()
            )),
        });
    };
    let token = match api::token(&credentials) {
        Ok(token) => token,
        Err(api::Failure::Refused(message)) => {
            return Ok(Action::Set {
                status: PlanStatus::Failed,
                attempts: candidate.plan.attempts,
                comment: Some(format!(
                    "{message}; 이전 승인 결과를 확인할 수 없어 정책을 바꾸지 않았습니다."
                )),
            });
        }
        Err(api::Failure::Uncertain(message)) => {
            return Ok(retry_or_fail(candidate.plan.attempts, message));
        }
    };
    let acl = match api::get_acl(&token) {
        Ok(acl) => acl,
        Err(api::Failure::Refused(message)) => {
            return Ok(Action::Set {
                status: PlanStatus::Failed,
                attempts: candidate.plan.attempts,
                comment: Some(format!(
                    "{message}; 이전 승인 결과를 확인할 수 없어 정책을 바꾸지 않았습니다."
                )),
            });
        }
        Err(api::Failure::Uncertain(message)) => {
            return Ok(retry_or_fail(candidate.plan.attempts, message));
        }
    };
    let planned = match policy::plan(&acl.policy, effect) {
        Ok(planned) => planned,
        Err(error) => {
            return Ok(Action::Set {
                status: PlanStatus::Failed,
                attempts: candidate.plan.attempts,
                comment: Some(format!(
                    "Tailscale 정책을 해석하지 못해 이전 승인 결과를 확인할 수 없었고, 정책을 바꾸지 않았습니다: {error}"
                )),
            });
        }
    };
    if !planned.changed {
        return Ok(Action::Set {
            status: PlanStatus::Applied,
            attempts: candidate.plan.attempts,
            comment: Some(format!(
                "이전에 승인한 Tailscale 접근 규칙 `{}` → `{}` `tcp:{}`이 적용된 것을 확인했습니다.",
                effect.source, effect.service, effect.port
            )),
        });
    }
    fresh_action(
        candidate,
        &acl,
        &effect.source,
        &effect.service,
        effect.port,
        "이전 승인 결과를 확인하지 못했고 규칙은 아직 적용되지 않았습니다. 다시 쓰지 않고 현재 정책으로 새 미리보기 `{question}`를 열었습니다.",
    )
}
