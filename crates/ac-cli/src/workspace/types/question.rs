use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(
    tag = "kind",
    content = "id",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum QuestionSubject {
    Wiki(String),
    Thread(String),
    Issue(String),
}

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
            alongside: false,
            recorded_at,
            grounds: String::new(),
            images: Vec::new(),
            evidence_html: String::new(),
            steps: Vec::new(),
            secret: None,
            withdrawal: None,
            recognition: None,
            tailscale: None,
            tailscale_approval_digest: None,
        }
    }
}
