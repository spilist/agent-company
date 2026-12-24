use super::super::wiki::Basis;
use super::{Question, Target};

impl Question {
    #[allow(clippy::too_many_arguments, clippy::new_without_default)]
    pub(crate) fn new(
        id: String,
        thread: String,
        actor: String,
        basis: Basis,
        response_basis: Basis,
        body: String,
        options: Vec<String>,
        respondent: String,
        affects: Vec<Target>,
        supersedes: Option<String>,
        recorded_at: String,
    ) -> Self {
        Self {
            about: None,
            id,
            thread,
            actor,
            basis,
            response_basis,
            body,
            options,
            respondent,
            affects,
            supersedes,
            recorded_at,
            grounds: String::new(),
            rule_changes: String::new(),
            images: Vec::new(),
            evidence_html: String::new(),
            withdrawal: None,
            recognition: None,
            tailscale: None,
            tailscale_approval_digest: None,
        }
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct RuleView {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rule_changes_html: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rule_table: bool,
}
