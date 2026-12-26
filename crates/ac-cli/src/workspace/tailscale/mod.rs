mod api;
mod apply;
mod cli;
mod policy;
#[cfg(test)]
mod tests;
mod tick;

use super::{
    Result,
    types::{
        Question,
        question::{AclEffect, AclPreview, Effect, SetupEffect},
    },
};
use crate::journal;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

pub const VAULT_SLUG: &str = "ac";
pub const VAULT_DESTINATION: &str = "tailscale";
pub const CLIENT_ID: &str = "TAILSCALE_OAUTH_CLIENT_ID";
pub const CLIENT_SECRET: &str = "TAILSCALE_OAUTH_CLIENT_SECRET";
pub const API_BASE_ENV: &str = "AC_TAILSCALE_API";
pub const DEFAULT_API_BASE: &str = "https://api.tailscale.com";
pub(super) const VAULT_RECIPE: &str =
    "ac vault set ac tailscale TAILSCALE_OAUTH_CLIENT_ID TAILSCALE_OAUTH_CLIENT_SECRET";

pub(super) fn repair_hint() -> String {
    format!(
        "볼트의 Tailscale OAuth 자격 증명을 확인하고 아래로 다시 넣은 뒤 `ac tailscale acl propose`를 다시 실행하세요.\n\n```sh\n{VAULT_RECIPE}\n```"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanStatus {
    Pending,
    Retrying,
    Declined,
    Applied,
    Conflict,
    Failed,
    VaultMissing,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanRecord {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<Effect>,
    pub status: PlanStatus,
    pub attempts: u32,
}

pub fn run(args: &[String]) -> Result<()> {
    cli::run(args)
}

pub fn tick(root: &std::path::Path) -> Result<Option<std::time::Duration>> {
    tick::tick(root)
}

pub(in crate::workspace) fn record_plan(
    db: &Connection,
    key: &str,
    asked: &serde_json::Value,
    at: &str,
) -> Result<()> {
    let asked = Question::deserialize(asked)?;
    let new = asked.id == key && asked.recorded_at == at;
    let Some(effect) = asked.tailscale.as_ref().filter(|_| new) else {
        return Ok(());
    };
    policy::validate_question_effect(effect, &asked.respondent, &asked.options)?;
    policy::validate_presentation(effect, &asked.body, &asked.grounds)?;
    let plan = PlanRecord {
        effect: None,
        status: PlanStatus::Pending,
        attempts: 0,
    };
    db.execute(
        "INSERT INTO workspace_tailscale_plans(question, document) VALUES (?1, ?2)",
        rusqlite::params![key, serde_json::to_string(&plan)?],
    )?;
    Ok(())
}

pub(in crate::workspace) fn record_choice(db: &Connection, question: &str) -> Result<()> {
    let stored: Question = journal::store::load(
        db,
        "SELECT document FROM workspace_questions WHERE id=?1",
        question,
    )?;
    let Some(Effect::Acl(effect)) = &stored.tailscale else {
        return Ok(());
    };
    let Some(preview) = &effect.preview else {
        return Ok(());
    };
    db.execute(
        "UPDATE workspace_questions SET document=json_set(document,'$.tailscale_approval_digest',?1) WHERE id=?2",
        rusqlite::params![preview.digest, question],
    )?;
    Ok(())
}
