mod files;
mod generated;
mod publication;
mod types;
mod view;

use super::{
    Result,
    generated::Facts,
    operations::nonblank,
    types::{Command, Request},
};
use crate::{
    journal::{
        self, Expected,
        generated::Phase,
        types::{Mission, Task},
    },
    storage,
};
pub use generated::RULES;
pub use publication::finish;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
pub use types::Wiki;
use types::{Proposal, Publication};
pub use view::{download, project};

pub fn head(db: &Connection, task: &str) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT publication FROM workspace_wiki_heads WHERE task=?1",
            [task],
            |row| row.get(0),
        )
        .optional()?)
}

pub fn current(db: &Connection, task: &Task, expected: Expected, report: &str) -> Result<bool> {
    let mission: Mission = journal::store::load(
        db,
        "SELECT document FROM missions WHERE id=?1",
        &task.mission,
    )?;
    Ok(task.state.phase == Phase::Accepted
        && task.basis(mission.current().revision) == expected
        && task.requirements().mission_revision == expected.mission_revision
        && task.latest_report.as_deref() == Some(report))
}

pub fn authority(db: &Connection, request: &Request, facts: &mut Facts) -> Result<()> {
    let (id, expected, report, previous, proposal) = match &request.command {
        Command::Propose {
            task,
            expected,
            report,
            previous,
            ..
        } => (task, *expected, report.clone(), previous.clone(), true),
        Command::Publish {
            task,
            expected,
            proposal,
        } => {
            let p: Proposal = journal::store::load(
                db,
                "SELECT document FROM workspace_proposals WHERE id=?1",
                proposal,
            )?;
            let matches = p.task == *task && p.expected == *expected;
            (task, *expected, p.report, p.previous, matches)
        }
        _ => return Ok(()),
    };
    let task: Task = journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", id)?;
    let mission: Mission = journal::store::load(
        db,
        "SELECT document FROM missions WHERE id=?1",
        &task.mission,
    )?;
    facts.current = task.basis(mission.current().revision) == expected
        && task.requirements().mission_revision == expected.mission_revision
        && task.latest_report.as_deref() == Some(&report);
    facts.accepted = task.state.phase == Phase::Accepted;
    facts.previous = head(db, id)? == previous;
    facts.proposal = proposal;
    Ok(())
}

pub fn execute(db: &Connection, request: &Request, at: &str) -> Result<Value> {
    match &request.command {
        Command::Propose {
            task,
            expected,
            report,
            previous,
            title,
            markdown,
        } => {
            nonblank(markdown, "Markdown conclusion")?;
            if title.trim() != title
                || title.is_empty()
                || title.len() > 160
                || title
                    .chars()
                    .any(|c| c.is_control() || matches!(c, '/' | '\\'))
            {
                return Err("Wiki title must contain 1 to 160 bytes without surrounding whitespace, control characters or path separators".into());
            }
            let source: Task =
                journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", task)?;
            let acceptance = source
                .assessments
                .last()
                .ok_or("An explicit assessment is required")?;
            let metadata = json!({"task":task,"report":report,"proposal":request.key,"requirements_revision":expected.revision,
                "mission_revision":expected.mission_revision,"generation":expected.generation,"accepted_by":acceptance.consumer,
                "assessment":acceptance.id,"author":request.actor});
            let content = format!(
                "---\n{}\n---\n\n{markdown}",
                serde_json::to_string_pretty(&metadata)?
            );
            let proposal = Proposal {
                id: request.key.clone(),
                task: task.clone(),
                expected: *expected,
                report: report.clone(),
                previous: previous.clone(),
                actor: request.actor.clone(),
                title: title.clone(),
                digest: storage::digest(content.as_bytes()),
                content,
                recorded_at: at.into(),
            };
            db.execute(
                "INSERT INTO workspace_proposals(id,task,document) VALUES (?1,?2,?3)",
                params![proposal.id, task, serde_json::to_string(&proposal)?],
            )?;
            Ok(json!({"proposal":proposal.id,"digest":proposal.digest}))
        }
        Command::Publish { task, proposal, .. } => {
            let p: Proposal = journal::store::load(
                db,
                "SELECT document FROM workspace_proposals WHERE id=?1",
                proposal,
            )?;
            let publication = Publication {
                id: request.key.clone(),
                task: task.clone(),
                proposal: p.id.clone(),
                expected: p.expected,
                report: p.report,
                previous: p.previous,
                title: p.title.clone(),
                path: format!("wiki/task-{task}/publication-{}/{}.md", p.id, p.title),
                digest: p.digest,
                publisher: request.actor.clone(),
                prepared_at: at.into(),
            };
            db.execute("INSERT INTO workspace_publications(id,task,proposal,state,document) VALUES (?1,?2,?3,'pending',?4)",
                params![request.key,task,proposal,serde_json::to_string(&publication)?])?;
            Ok(
                json!({"publication":publication.id,"path":publication.path,"digest":publication.digest}),
            )
        }
        _ => Err("A wiki proposal or publication is required".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::generated::{self, File};
    use serde_json::json;

    #[test]
    fn generated_publication_decisions_match_lean() {
        let mut cases = vec![];
        let mut results = vec![];
        for current in [false, true] {
            for previous in [false, true] {
                for file in [File::Missing, File::Matching, File::Different] {
                    cases.push(
                        json!({"current":current,"previous":previous,"file":format!("{file:?}")}),
                    );
                    results.push(format!("{:?}", generated::decide(current, previous, file)));
                }
            }
        }
        assert_eq!(
            results,
            crate::test_lean::evaluate_operation::<_, Vec<String>>(
                "journal",
                "publication-eval",
                &cases
            )
        );
    }
}
