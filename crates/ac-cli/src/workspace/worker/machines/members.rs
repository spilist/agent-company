use super::{Result, Survey, now, rules, survey_credits};
use crate::journal::Journal;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub(super) struct MemberView {
    slot: u64,
    agent: Option<String>,
    name: Option<String>,
    task: Option<String>,
    sortie: Option<String>,
    class: crate::workspace::worker::generated::Progress,
    kinds: Vec<crate::workspace::worker::progress::Kind>,
    advanced_at: u64,
    sampled_at: u64,
}

fn current_sortie(
    journal: &Journal,
    member: &crate::workspace::worker::progress::Member,
) -> Option<String> {
    let task = journal
        .tasks
        .iter()
        .find(|t| Some(&t.id) == member.task.as_ref())?;
    let current = task.current_sortie.as_ref()?;
    let sortie = task.sorties.iter().find(|s| &s.id == current)?;
    let owned = match (&member.sortie, &member.name) {
        (Some(bound), _) => bound == current,
        (None, Some(name)) => &sortie.owner == name,
        (None, None) => false,
    };
    owned.then(|| current.clone())
}

fn member_view(
    journal: &Journal,
    member: &crate::workspace::worker::progress::Member,
    fresh: bool,
    time: u64,
) -> MemberView {
    let prev = if member.candidate {
        crate::workspace::worker::generated::Progress::Candidate
    } else {
        crate::workspace::worker::generated::Progress::Running
    };
    let current = fresh && rules::reading_fresh(member.sampled_at, time, None);
    MemberView {
        slot: member.slot,
        agent: member.agent.clone(),
        name: member.name.clone(),
        task: member.task.clone(),
        sortie: current_sortie(journal, member),
        class: crate::workspace::worker::generated::progress(
            current && member.readable && member.advanced_at <= member.sampled_at,
            member.advanced_at,
            member.sampled_at,
            prev,
        ),
        kinds: member.kinds.clone(),
        advanced_at: member.advanced_at,
        sampled_at: member.sampled_at,
    }
}

pub(in crate::workspace::worker) fn reported(base: &str) -> Result<Survey> {
    let (mut survey, _) = survey_credits(base)?;
    survey.members = crate::workspace::worker::progress::members(base, now())
        .ok_or("Cannot read this machine's slots")?;
    Ok(survey)
}

pub(super) fn views(
    journal: &Journal,
    survey: Option<&Survey>,
    fresh: bool,
    time: u64,
) -> Vec<MemberView> {
    survey.map_or_else(Vec::new, |s| {
        s.members
            .iter()
            .map(|m| member_view(journal, m, fresh, time))
            .collect()
    })
}

#[cfg(test)]
#[path = "members_tests.rs"]
mod tests;
