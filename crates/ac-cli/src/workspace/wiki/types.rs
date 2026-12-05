use crate::journal::Expected;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
pub struct Proposal {
    pub id: String,
    pub task: String,
    pub expected: Expected,
    pub report: String,
    pub previous: Option<String>,
    pub actor: String,
    pub title: String,
    pub content: String,
    pub digest: String,
    pub recorded_at: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Publication {
    pub id: String,
    pub task: String,
    pub proposal: String,
    pub expected: Expected,
    pub report: String,
    pub previous: Option<String>,
    pub title: String,
    pub path: String,
    pub digest: String,
    pub publisher: String,
    pub prepared_at: String,
}

#[derive(Serialize)]
pub struct ProposalView {
    #[serde(flatten)]
    pub proposal: Proposal,
    pub current: bool,
    pub html: String,
}

#[derive(Serialize)]
pub struct PublicationView {
    #[serde(flatten)]
    pub publication: Publication,
    pub state: String,
    pub resolved_at: Option<String>,
    pub problem: Option<String>,
    pub head: bool,
    pub current: bool,
    pub observation: String,
    pub html: Option<String>,
}

#[derive(Serialize)]
pub struct Wiki {
    pub proposals: Vec<ProposalView>,
    pub publications: Vec<PublicationView>,
}
