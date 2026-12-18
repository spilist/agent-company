mod api;
mod apply;
mod cli;
mod policy;
#[cfg(test)]
mod tests;
mod tick;

use super::{Result, types::Question};
use crate::journal;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

pub const VAULT_SLUG: &str = "ac";
pub const VAULT_DESTINATION: &str = "tailscale";
pub const CLIENT_ID: &str = "TAILSCALE_OAUTH_CLIENT_ID";
pub const CLIENT_SECRET: &str = "TAILSCALE_OAUTH_CLIENT_SECRET";
pub const API_BASE_ENV: &str = "AC_TAILSCALE_API";
pub const DEFAULT_API_BASE: &str = "https://api.tailscale.com";
pub(super) const VAULT_RECIPE: &str = "read -rsp 'Tailscale OAuth Client ID: ' ID; echo\n\
read -rsp 'Tailscale OAuth Client secret: ' SECRET; echo\n\
printf 'TAILSCALE_OAUTH_CLIENT_ID=%s\\nTAILSCALE_OAUTH_CLIENT_SECRET=%s\\n' \"$ID\" \"$SECRET\" | ac vault import ac tailscale\n\
unset ID SECRET";

pub(super) fn repair_hint() -> String {
    format!(
        "볼트의 Tailscale OAuth 자격 증명을 확인하고 아래로 다시 넣은 뒤 `ac tailscale acl propose`를 다시 실행하세요.\n\n```sh\n{VAULT_RECIPE}\n```"
    )
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AclEffect {
    pub source: String,
    pub service: String,
    pub port: u16,
    pub base_etag: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<AclPreview>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AclPreview {
    pub summary: String,
    pub diff: String,
    pub plan_digest: String,
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupEffect {
    pub source: String,
    pub service: String,
    pub port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
    Acl(AclEffect),
    Setup(SetupEffect),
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
    pub effect: Effect,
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
    question: &str,
    effect: Option<&Effect>,
) -> Result<()> {
    let Some(effect) = effect else {
        return Ok(());
    };
    let stored: Question = journal::store::load(
        db,
        "SELECT document FROM workspace_questions WHERE id=?1",
        question,
    )?;
    policy::validate_question_effect(effect, &stored.respondent, &stored.options)?;
    policy::validate_presentation(effect, &stored.body, &stored.grounds)?;
    let plan = PlanRecord {
        effect: effect.clone(),
        status: PlanStatus::Pending,
        attempts: 0,
    };
    db.execute(
        "INSERT INTO workspace_tailscale_plans(question, document) VALUES (?1, ?2)",
        rusqlite::params![question, serde_json::to_string(&plan)?],
    )?;
    Ok(())
}
