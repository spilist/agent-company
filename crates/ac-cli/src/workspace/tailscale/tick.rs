use super::{
    AclEffect, Effect, PlanRecord, PlanStatus, Result, SetupEffect, VAULT_RECIPE, api, policy,
    repair_hint,
};
use crate::workspace::{board::generated::Asking, conversation, store};
use rusqlite::OptionalExtension;
use std::{env, path::Path, time::Duration};

const MAX_ATTEMPTS: u32 = 3;
const RETRY_DELAY: Duration = Duration::from_secs(2);
const IDLE_DELAY: Duration = Duration::from_secs(60);

pub(super) struct Candidate {
    pub(super) question: String,
    pub(super) plan: PlanRecord,
    pub(super) thread: String,
    state: Asking,
    respondent: String,
    recognition: Option<String>,
    answer: Option<(String, String)>,
}

pub(super) struct NewQuestion {
    pub(super) key: String,
    pub(super) body: String,
    pub(super) grounds: String,
    pub(super) effect: Effect,
}

pub(super) enum Action {
    Set {
        status: PlanStatus,
        attempts: u32,
        comment: Option<String>,
    },
    Retry {
        attempts: u32,
    },
    Followup {
        status: PlanStatus,
        comment: String,
        question: NewQuestion,
    },
}

pub(super) fn key(prefix: &str, parts: &[&str]) -> String {
    let digest = crate::storage::digest(parts.join("\0").as_bytes());
    format!("{prefix}-{}", &digest[..24])
}

fn candidates(root: &Path) -> Result<Vec<Candidate>> {
    let db = crate::storage::read_database(&root.join("journal.sqlite3"))?;
    let rows = {
        let mut statement = db.prepare(
            "SELECT question, document FROM workspace_tailscale_plans \
             WHERE json_extract(document,'$.status') IN ('pending','retrying') ORDER BY question",
        )?;
        statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    let mut found = Vec::new();
    for (question, document) in rows {
        let plan: PlanRecord = serde_json::from_str(&document)?;
        let view = conversation::question(&db, &question, None)?;
        let answer = match &view.answer {
            Some(id) => db
                .query_row(
                    "SELECT actor, body FROM workspace_comments WHERE id=?1",
                    [id],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                )
                .optional()?,
            None => None,
        };
        found.push(Candidate {
            question,
            plan,
            thread: view.question.thread,
            state: view.state,
            respondent: view.question.respondent,
            recognition: view
                .question
                .recognition
                .map(|recognition| recognition.choice),
            answer,
        });
    }
    Ok(found)
}

fn retry_or_fail(attempts: u32, message: String) -> Action {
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

#[allow(clippy::too_many_arguments)]
fn followup(
    question: &str,
    old_status: PlanStatus,
    comment: String,
    source: &str,
    service: &str,
    port: u16,
    base_etag: String,
    diff: String,
    reason: Option<&str>,
) -> Action {
    let new_key = key(
        "ts-acl",
        &[question, &base_etag, source, service, &port.to_string()],
    );
    let question_text = match reason {
        Some(reason) => format!(
            "{reason} Tailscale 접근 규칙을 적용할까요? `{source}` → `{service}` `tcp:{port}`"
        ),
        None => format!("Tailscale 접근 규칙을 적용할까요? `{source}` → `{service}` `tcp:{port}`"),
    };
    Action::Followup {
        status: old_status,
        comment: comment.replace("{question}", &new_key),
        question: NewQuestion {
            key: new_key,
            body: question_text,
            grounds: format!("바뀌는 줄:\n\n```diff\n{diff}```"),
            effect: Effect::Acl(AclEffect {
                source: source.to_owned(),
                service: service.to_owned(),
                port,
                base_etag,
            }),
        },
    }
}

fn conflict_action(
    candidate: &Candidate,
    acl: &api::Acl,
    source: &str,
    service: &str,
    port: u16,
    diff: String,
) -> Action {
    let old = candidate.question.as_str();
    let new_key = key(
        "ts-acl",
        &[old, &acl.etag, source, service, &port.to_string()],
    );
    let comment = format!(
        "다른 변경이 먼저 적용되어 정책을 덮어쓰지 않았습니다. 새 변경을 계산해 새 결정 `{new_key}`를 열었습니다."
    );
    followup(
        old,
        PlanStatus::Conflict,
        comment,
        source,
        service,
        port,
        acl.etag.clone(),
        diff,
        Some("Tailscale 정책이 그 사이 바뀌었습니다."),
    )
}

fn acl_decision(candidate: &Candidate, effect: &AclEffect) -> Result<Action> {
    let home_value = env::var_os("HOME").ok_or("Missing HOME")?;
    let home = Path::new(&home_value);
    let Some(credentials) = api::read_credentials(home)? else {
        return Ok(Action::Set {
            status: PlanStatus::Failed,
            attempts: candidate.plan.attempts,
            comment: Some(format!(
                "볼트에 Tailscale OAuth 자격 증명이 없어 변경하지 않았습니다.\n\n{}",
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
                    "{message}; 정책을 바꾸지 않았습니다.\n\n{}",
                    repair_hint()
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
                    "{message}; 정책을 바꾸지 않았습니다.\n\n{}",
                    repair_hint()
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
                    "Tailscale 정책을 해석하지 못해 변경하지 않았습니다: {error}"
                )),
            });
        }
    };
    if !planned.changed {
        return Ok(Action::Set {
            status: PlanStatus::Applied,
            attempts: candidate.plan.attempts,
            comment: Some(format!(
                "Tailscale 접근 규칙 `{}` → `{}` `tcp:{}`은 이미 적용되어 있습니다.",
                effect.source, effect.service, effect.port
            )),
        });
    }
    if acl.etag != effect.base_etag {
        return Ok(conflict_action(
            candidate,
            &acl,
            &effect.source,
            &effect.service,
            effect.port,
            planned.diff,
        ));
    }
    if candidate.plan.attempts >= MAX_ATTEMPTS {
        return Ok(Action::Set {
            status: PlanStatus::Failed,
            attempts: candidate.plan.attempts,
            comment: Some(
                "Tailscale API 결과를 확인하지 못했습니다. 이전 갱신이 적용됐을 수 있으니 Tailscale 정책을 확인한 뒤 다시 요청해 주세요."
                    .into(),
            ),
        });
    }
    match api::post_acl(&token, &effect.base_etag, &planned.policy) {
        api::Posted::Success => Ok(Action::Set {
            status: PlanStatus::Applied,
            attempts: candidate.plan.attempts,
            comment: Some(format!(
                "Tailscale 접근 규칙 `{}` → `{}` `tcp:{}`을 적용했습니다.",
                effect.source, effect.service, effect.port
            )),
        }),
        api::Posted::Conflict => match api::get_acl(&token) {
            Ok(now) => {
                let planned_now = match policy::plan(&now.policy, effect) {
                    Ok(planned) => planned,
                    Err(error) => {
                        return Ok(Action::Set {
                            status: PlanStatus::Failed,
                            attempts: candidate.plan.attempts,
                            comment: Some(format!(
                                "Tailscale 정책을 해석하지 못해 변경하지 않았습니다: {error}"
                            )),
                        });
                    }
                };
                if !planned_now.changed {
                    Ok(Action::Set {
                        status: PlanStatus::Applied,
                        attempts: candidate.plan.attempts,
                        comment: Some(format!(
                            "Tailscale 접근 규칙 `{}` → `{}` `tcp:{}`이 적용된 것을 확인했습니다.",
                            effect.source, effect.service, effect.port
                        )),
                    })
                } else if now.etag == effect.base_etag {
                    Ok(retry_or_fail(
                        candidate.plan.attempts,
                        "Tailscale 정책 갱신이 충돌했지만 ETag가 같습니다".into(),
                    ))
                } else {
                    Ok(conflict_action(
                        candidate,
                        &now,
                        &effect.source,
                        &effect.service,
                        effect.port,
                        planned_now.diff,
                    ))
                }
            }
            Err(api::Failure::Refused(message)) => Ok(Action::Set {
                status: PlanStatus::Failed,
                attempts: candidate.plan.attempts,
                comment: Some(format!(
                    "{message}; 정책을 바꾸지 않았습니다.\n\n{}",
                    repair_hint()
                )),
            }),
            Err(api::Failure::Uncertain(message)) => {
                Ok(retry_or_fail(candidate.plan.attempts, message))
            }
        },
        api::Posted::Refused(message) => Ok(Action::Set {
            status: PlanStatus::Failed,
            attempts: candidate.plan.attempts,
            comment: Some(format!("{message}; 정책을 바꾸지 않았습니다.")),
        }),
        api::Posted::Uncertain(message) => Ok(retry_or_fail(candidate.plan.attempts, message)),
    }
}

fn setup_decision(candidate: &Candidate, effect: &SetupEffect) -> Result<Action> {
    let home_value = env::var_os("HOME").ok_or("Missing HOME")?;
    let home = Path::new(&home_value);
    let Some(credentials) = api::read_credentials(home)? else {
        return Ok(Action::Set {
            status: PlanStatus::VaultMissing,
            attempts: candidate.plan.attempts,
            comment: Some(format!(
                "볼트에 OAuth 자격 증명이 아직 없습니다. 아래를 실행한 뒤 `ac tailscale acl propose`를 다시 실행하세요.\n\n```sh\n{VAULT_RECIPE}\n```"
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
                    "{message}; 정책을 바꾸지 않았습니다.\n\n{}",
                    repair_hint()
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
                    "{message}; 정책을 바꾸지 않았습니다.\n\n{}",
                    repair_hint()
                )),
            });
        }
        Err(api::Failure::Uncertain(message)) => {
            return Ok(retry_or_fail(candidate.plan.attempts, message));
        }
    };
    let acl_effect = AclEffect {
        source: effect.source.clone(),
        service: effect.service.clone(),
        port: effect.port,
        base_etag: acl.etag.clone(),
    };
    let planned = match policy::plan(&acl.policy, &acl_effect) {
        Ok(planned) => planned,
        Err(error) => {
            return Ok(Action::Set {
                status: PlanStatus::Failed,
                attempts: candidate.plan.attempts,
                comment: Some(format!(
                    "Tailscale 정책을 해석하지 못해 변경하지 않았습니다: {error}"
                )),
            });
        }
    };
    if !planned.changed {
        return Ok(Action::Set {
            status: PlanStatus::Applied,
            attempts: candidate.plan.attempts,
            comment: Some(format!(
                "Tailscale 접근 규칙 `{}` → `{}` `tcp:{}`은 이미 적용되어 있습니다.",
                effect.source, effect.service, effect.port
            )),
        });
    }
    let new_key = key(
        "ts-acl",
        &[
            &candidate.question,
            &acl.etag,
            &effect.source,
            &effect.service,
            &effect.port.to_string(),
        ],
    );
    let comment = format!("ACL 변경 결정 `{new_key}`를 열었습니다.");
    Ok(Action::Followup {
        status: PlanStatus::Applied,
        comment,
        question: NewQuestion {
            key: new_key,
            body: format!(
                "Tailscale 접근 규칙을 적용할까요? `{}` → `{}` `tcp:{}`",
                effect.source, effect.service, effect.port
            ),
            grounds: format!("바뀌는 줄:\n\n```diff\n{}```", planned.diff),
            effect: Effect::Acl(acl_effect),
        },
    })
}

fn decide(candidate: &Candidate) -> Result<Option<Action>> {
    if let Some((actor, body)) = &candidate.answer {
        if candidate.respondent != "commander" || actor != "commander" {
            return Ok(Some(Action::Set {
                status: PlanStatus::Failed,
                attempts: candidate.plan.attempts,
                comment: None,
            }));
        }
        if !policy::approved_choice(
            &candidate.plan.effect,
            &candidate.respondent,
            actor,
            candidate.recognition.as_deref(),
            body,
        ) {
            return Ok(Some(Action::Set {
                status: PlanStatus::Declined,
                attempts: candidate.plan.attempts,
                comment: None,
            }));
        }
        return Ok(Some(match &candidate.plan.effect {
            Effect::Acl(effect) => acl_decision(candidate, effect)?,
            Effect::Setup(effect) => setup_decision(candidate, effect)?,
        }));
    }
    if matches!(
        candidate.state,
        Asking::Withdrawn | Asking::Superseded | Asking::Stale
    ) {
        return Ok(Some(Action::Set {
            status: PlanStatus::Cancelled,
            attempts: candidate.plan.attempts,
            comment: None,
        }));
    }
    Ok(None)
}

pub fn tick(root: &Path) -> Result<Option<Duration>> {
    {
        let db = crate::storage::read_database(&root.join("journal.sqlite3"))?;
        store::schema(&db)?;
    }
    let pending = candidates(root)?;
    if pending.is_empty() {
        return Ok(Some(IDLE_DELAY));
    }
    let mut retry = false;
    for candidate in &pending {
        if let Some(action) = decide(candidate)?
            && super::apply::apply_action(root, candidate, action)?
        {
            retry = true;
        }
    }
    Ok(Some(if retry { RETRY_DELAY } else { IDLE_DELAY }))
}
