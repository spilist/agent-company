use super::{
    Result, current, files,
    generated::{self, Decision},
    head,
    types::{Proposal, Publication},
};
use crate::{journal, storage, workspace::store::ReceiptUncertain};
use rusqlite::{Connection, params};
use std::path::Path;

pub fn finish(root: &Path, key: &str) -> Result<()> {
    let result = recover(root,key).map_err(|e| ReceiptUncertain(format!("Publication outcome may be incomplete ({e}); retry the identical publish request to reconcile its file and adoption.")))?;
    match result {
        None => Ok(()),
        Some(problem) => Err(problem.into()),
    }
}

fn recover(root: &Path, key: &str) -> Result<Option<String>> {
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    let result = recover_in(&tx, root, key)?;
    tx.commit()?;
    Ok(result)
}

pub fn reconcile(db: &Connection, root: &Path, key: &str) -> Result<serde_json::Value> {
    let problem = recover_in(db, root, key)?;
    let state: String = db.query_row(
        "SELECT state FROM workspace_publications WHERE id=?1",
        [key],
        |r| r.get(0),
    )?;
    Ok(serde_json::json!({"publication":key,"state":state,"problem":problem}))
}

fn recover_in(tx: &Connection, root: &Path, key: &str) -> Result<Option<String>> {
    let (state, encoded, problem): (String, String, Option<String>) = tx.query_row(
        "SELECT state,document,problem FROM workspace_publications WHERE id=?1",
        [key],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    if state == "published" {
        return Ok(None);
    }
    if state != "pending" {
        return Ok(Some(problem.unwrap_or(state)));
    }
    let publication: Publication = serde_json::from_str(&encoded)?;
    let valid = current(
        tx,
        &publication.thread,
        publication.basis.as_ref(),
        super::standing(publication.progress),
    )?;
    let previous = publication
        .basis
        .as_ref()
        .is_some_and(|b| head(tx, &publication.thread).is_ok_and(|h| h == b.previous));
    let covered = super::covered(tx, &publication.thread, publication.basis.as_ref())?;
    let authorized = match &publication.authority {
        Some(authority) => crate::workspace::authority::valid(
            tx,
            authority,
            &publication.publisher,
            &crate::workspace::threads::target(tx, &publication.thread)?.key(),
            crate::workspace::types::Capability::Publish,
        )?,
        None => false,
    };
    let proposal = super::load(tx, &publication.proposal)?;
    let reviewed = proposal.basis == publication.basis
        && proposal.digest == publication.digest
        && super::reviews::ready(tx, &proposal)?;
    if !super::decisions_complete(
        &proposal.content,
        &super::decisions_for(tx, &publication.thread)?,
    ) {
        let problem = "The Decisions Made section is incomplete. It must list every answered decision with its source. Prepare a new proposal.";
        resolve(tx, key, "superseded", Some(problem))?;
        return Ok(Some(problem.into()));
    }
    let mut observation = files::observe(root, &publication.path, &publication.digest)?;
    let mut decision = generated::decide(
        valid,
        previous,
        covered,
        authorized,
        reviewed,
        observation.state,
    );
    if decision == Decision::Write {
        let proposal: Proposal = journal::store::load(
            tx,
            "SELECT document FROM workspace_proposals WHERE id=?1",
            &publication.proposal,
        )?;
        if storage::digest(proposal.content.as_bytes()) != publication.digest {
            return Err(
                "Stored proposal content does not match the prepared publication digest".into(),
            );
        }
        files::create(root, &publication.path, &proposal.content)?;
        observation = files::observe(root, &publication.path, &publication.digest)?;
        decision = generated::decide(
            valid,
            previous,
            covered,
            authorized,
            reviewed,
            observation.state,
        );
    }
    let problem = match decision {
        Decision::Adopt => {
            files::sync(root, &publication.path)?;
            tx.execute("INSERT INTO workspace_wiki_heads(thread,publication) VALUES (?1,?2) ON CONFLICT(thread) DO UPDATE SET publication=excluded.publication",params![publication.thread,key])?;
            resolve(tx,key,"published",None)?;
            None
        }
        Decision::Conflict => {
            let problem = "The publication file differs from the reviewed content. It was preserved without replacement; review it and prepare a new proposal.";
            resolve(tx,key,"conflict",Some(problem))?;
            Some(problem.into())
        }
        Decision::Superseded => {
            let problem = "The conversation, task, review, previous adoption or original authority is no longer eligible. This publication is historical; review current work and prepare a new proposal.";
            resolve(tx,key,"superseded",Some(problem))?;
            Some(problem.into())
        }
        Decision::Write => return Err("The publication file is still absent after creation; inspect storage and retry the identical request".into()),
    };
    Ok(problem)
}

fn resolve(db: &Connection, key: &str, state: &str, problem: Option<&str>) -> Result<()> {
    db.execute("UPDATE workspace_publications SET state=?2,problem=?3,resolved_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1",params![key,state,problem])?;
    Ok(())
}
