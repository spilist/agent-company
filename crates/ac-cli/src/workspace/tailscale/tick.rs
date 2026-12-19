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
    effect: Option<Effect>,
    pub(super) thread: String,
    state: Asking,
    respondent: String,
    body: String,
    grounds: String,
    approval: Option<String>,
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
        question: Box<NewQuestion>,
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
        let effect = view
            .question
            .tailscale
            .clone()
            .or_else(|| plan.effect.clone());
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
            effect,
            thread: view.question.thread,
            state: view.state,
            respondent: view.question.respondent,
            body: view.question.body,
            grounds: view.question.grounds,
            approval: view.question.tailscale_approval_digest,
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
fn followup(question: &str, old_status: PlanStatus, comment: String, effect: AclEffect) -> Action {
    let preview = effect.preview.as_ref().expect("bound ACL preview");
    let new_key = key(
        "ts-acl",
        &[
            question,
            &effect.base_etag,
            &effect.source,
            &effect.service,
            &effect.port.to_string(),
        ],
    );
    Action::Followup {
        status: old_status,
        comment: comment.replace("{question}", &new_key),
        question: Box::new(NewQuestion {
            key: new_key,
            body: preview.summary.clone(),
            grounds: policy::grounds(&preview.diff),
            effect: Effect::Acl(effect),
        }),
    }
}

fn conflict_action(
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

fn fresh_action(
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

fn acl_decision(candidate: &Candidate, effect: &AclEffect) -> Result<Action> {
    if let Err(error) = policy::validate_presentation(
        &Effect::Acl(effect.clone()),
        &candidate.body,
        &candidate.grounds,
    ) {
        return Ok(Action::Set {
            status: PlanStatus::Failed,
            attempts: candidate.plan.attempts,
            comment: Some(format!(
                "승인된 미리보기를 확인하지 못해 정책을 바꾸지 않았습니다: {error}"
            )),
        });
    }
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
        return conflict_action(
            candidate,
            &acl,
            &effect.source,
            &effect.service,
            effect.port,
        );
    }
    if let Err(error) = policy::validate_for_apply(
        effect,
        &acl.policy,
        &planned,
        &candidate.body,
        &candidate.grounds,
    ) {
        return fresh_action(
            candidate,
            &acl,
            &effect.source,
            &effect.service,
            effect.port,
            &format!(
                "승인된 미리보기와 다시 계산한 계획이 달라 정책을 바꾸지 않았습니다 ({error}). 새 변경을 계산해 새 결정 `{{question}}`를 열었습니다."
            ),
        );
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
                    conflict_action(
                        candidate,
                        &now,
                        &effect.source,
                        &effect.service,
                        effect.port,
                    )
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
        preview: None,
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
    let acl_effect = policy::bind_preview(&acl.policy, acl_effect, &planned)?;
    let preview = acl_effect.preview.as_ref().expect("bound ACL preview");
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
        question: Box::new(NewQuestion {
            key: new_key,
            body: preview.summary.clone(),
            grounds: policy::grounds(&preview.diff),
            effect: Effect::Acl(acl_effect),
        }),
    })
}

fn reconcile_legacy(candidate: &Candidate, effect: &AclEffect) -> Result<Action> {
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
    let planned = policy::plan(&acl.policy, effect)?;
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

fn decide(candidate: &Candidate) -> Result<Option<Action>> {
    if let Some((actor, body)) = &candidate.answer {
        if candidate.respondent != "commander" || actor != "commander" {
            return Ok(Some(Action::Set {
                status: PlanStatus::Failed,
                attempts: candidate.plan.attempts,
                comment: None,
            }));
        }
        let Some(effect) = &candidate.effect else {
            return Ok(Some(Action::Set {
                status: PlanStatus::Failed,
                attempts: candidate.plan.attempts,
                comment: Some(
                    "승인할 Tailscale 계획이 질문 문서에 없어 정책을 바꾸지 않았습니다.".into(),
                ),
            }));
        };
        if !policy::approved_choice(
            effect,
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
        if !policy::approval_matches_recorded_choice(effect, candidate.approval.as_deref()) {
            if let Effect::Acl(acl) = effect
                && acl.preview.is_none()
                && candidate.plan.status == PlanStatus::Retrying
            {
                return reconcile_legacy(candidate, acl).map(Some);
            }
            return Ok(Some(Action::Set {
                status: PlanStatus::Failed,
                attempts: candidate.plan.attempts,
                comment: Some(
                    "선택 때 본 Tailscale 계획 판과 현재 계획 판이 달라 정책을 바꾸지 않았습니다."
                        .into(),
                ),
            }));
        }
        return Ok(Some(match effect {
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
