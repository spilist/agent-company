//! Company statistics from worker records: how many workers were started per task,
//! how each of them ended, and how long a waiting task waited for the next worker.
//!
//! Definitions, so every number on the company index can be checked against a record:
//! a sortie's claim time is `sorties[].recorded_at`; a sortie has no end time of its
//! own, so its reported time is the latest linked report's `recorded_at` and its
//! seconds are that minus the claim time. A sortie without any linked report has no
//! reported time. `ended_by` is `report` for a delivered report, `wait` for a waiting
//! report, `uncertain` for an uncertain report, and absent when there is no report.
//! A waiting sortie's wait gap is the next sortie's claim time minus the waiting
//! report's time, shown only when that waiting report is the sortie's latest report and
//! another sortie of the same task follows. The last seven days are in [`week`].
//! Partial completion has no structured journal field. Leave that measurement and
//! unknown token counts absent until reported explicitly.

use crate::journal::types::{Journal, Outcome};
use serde::Serialize;

use super::task_time::seconds;

mod week;
pub(crate) use week::Event as WeekEvent;
pub use week::{Asked, asked};

#[derive(Serialize)]
pub struct SortieStats {
    pub sortie: String,
    pub owner: String,
    pub claimed_at: String,
    /// The linked report ids, earliest first.
    pub reports: Vec<String>,
    /// `report`, `wait` or `uncertain` from the latest linked report, or absent.
    pub ended_by: Option<String>,
    /// The latest linked report's time, or absent when there is none.
    pub reported_at: Option<String>,
    /// Reported minus claimed, only when both times are known.
    pub seconds: Option<u64>,
}

#[derive(Serialize)]
pub struct TaskStats {
    pub task: String,
    pub title: String,
    pub sorties: Vec<SortieStats>,
    pub delivered: u64,
    pub waiting: u64,
    pub uncertain: u64,
    pub without_report: u64,
    pub wasted: u64,
    pub partial_reports: Option<Vec<String>>,
}

#[derive(Serialize)]
pub struct Gap {
    pub task: String,
    pub from_report: String,
    pub to_sortie: String,
    pub seconds: Option<u64>,
}

#[derive(Serialize)]
pub struct Totals {
    pub tasks: u64,
    pub sorties: u64,
    pub delivered: u64,
    pub waiting: u64,
    pub uncertain: u64,
    pub without_report: u64,
    pub wasted: u64,
    pub partial_reports: Option<u64>,
    pub wait_gaps: u64,
}

#[derive(Serialize)]
pub struct Stats {
    pub observed_at: String,
    pub tasks: Vec<TaskStats>,
    pub gaps: Vec<Gap>,
    pub totals: Totals,
    /// The last seven days of waiting, absent when the observation time cannot be read.
    pub week: Option<week::Week>,
    /// No per-sortie token record exists in the journal; the page shows `기록 없음`.
    pub tokens: Option<String>,
}

/// The statistics the whole-company board carries, read from only what they are built from,
/// so the stats view can follow the clock without building the board.
pub(super) fn read(root: &std::path::Path, viewer: Option<&str>) -> super::Result<Stats> {
    let mut db = crate::storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    super::store::schema(&tx)?;
    let journal = crate::journal::store::show_in(&tx, root, None)?;
    let every = super::threads::all(&tx)?;
    let questions = super::conversation::questions(&tx, &every, viewer)?;
    Ok(project(
        &journal,
        &super::worker::seat::never_took(root),
        &asked(&tx, &every, &questions)?,
    ))
}

pub(crate) fn screen_events(tx: &rusqlite::Connection) -> super::Result<Vec<WeekEvent>> {
    let mut statement = tx.prepare(
        "SELECT sequence,
                json_extract(receipt,'$.key'),
                json_extract(receipt,'$.object'),
                json_extract(request,'$.actor'),
                json_extract(receipt,'$.recorded_at'),
                json_extract(receipt,'$.state.phase')
         FROM journal ORDER BY sequence",
    )?;
    Ok(statement
        .query_map([], |row| {
            Ok(WeekEvent {
                sequence: row.get(0)?,
                key: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                object: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                actor: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                recorded_at: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                phase: match row.get::<_, Option<String>>(5)?.as_deref() {
                    Some("ready") => Some(crate::journal::generated::Phase::Ready),
                    Some("running") => Some(crate::journal::generated::Phase::Running),
                    Some("waiting") => Some(crate::journal::generated::Phase::Waiting),
                    Some("reported") => Some(crate::journal::generated::Phase::Reported),
                    Some("accepted") => Some(crate::journal::generated::Phase::Accepted),
                    Some("cancelled") => Some(crate::journal::generated::Phase::Cancelled),
                    _ => None,
                },
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?)
}

pub(super) fn shown(
    tx: &rusqlite::Connection,
    root: &std::path::Path,
    journal: &Journal,
    (every, questions): (&[super::types::Thread], &[super::types::QuestionView]),
    screen: bool,
) -> super::Result<Stats> {
    let starts = super::worker::seat::never_took(root);
    let asked = asked(tx, every, questions)?;
    Ok(match screen {
        true => project_events(journal, &starts, &asked, &screen_events(tx)?),
        false => project(journal, &starts, &asked),
    })
}

/// The statistics of the journal as shown, sorted by task id and sortie claim time.
pub fn project(journal: &Journal, starts: &[(String, String)], asked: &[Asked]) -> Stats {
    project_events(journal, starts, asked, &week::events(journal))
}

pub(crate) fn project_events(
    journal: &Journal,
    starts: &[(String, String)],
    asked: &[Asked],
    events: &[week::Event],
) -> Stats {
    let mut tasks: Vec<TaskStats> = journal
        .tasks
        .iter()
        .map(|task| {
            let mut sorties: Vec<_> = task.sorties.iter().collect();
            sorties.sort_by(|a, b| a.recorded_at.cmp(&b.recorded_at));
            let mut stats = Vec::new();
            let mut delivered = 0;
            let mut waiting = 0;
            let mut uncertain = 0;
            let mut without_report = 0;
            for sortie in &sorties {
                let mut reports: Vec<_> = task
                    .reports
                    .iter()
                    .filter(|report| report.sortie == sortie.id)
                    .collect();
                reports.sort_by(|a, b| a.recorded_at.cmp(&b.recorded_at));
                let latest = reports.last();
                let (ended_by, reported_at) = match latest {
                    Some(report) => (
                        Some(
                            match report.outcome {
                                Outcome::Delivered => "report",
                                Outcome::Waiting => "wait",
                                Outcome::Uncertain => "uncertain",
                            }
                            .to_owned(),
                        ),
                        Some(report.recorded_at.clone()),
                    ),
                    None => (None, None),
                };
                match ended_by.as_deref() {
                    Some("report") => delivered += 1,
                    Some("wait") => waiting += 1,
                    Some("uncertain") => uncertain += 1,
                    _ => without_report += 1,
                }
                let seconds = match (&reported_at, seconds(&sortie.recorded_at)) {
                    (Some(reported), Some(claim)) => {
                        seconds(reported).and_then(|end| u64::try_from(end - claim).ok())
                    }
                    _ => None,
                };
                stats.push(SortieStats {
                    sortie: sortie.id.clone(),
                    owner: sortie.owner.clone(),
                    claimed_at: sortie.recorded_at.clone(),
                    reports: reports.iter().map(|report| report.id.clone()).collect(),
                    ended_by,
                    reported_at,
                    seconds,
                });
            }
            TaskStats {
                task: task.id.clone(),
                title: task
                    .revisions
                    .last()
                    .map(|revision| revision.title.clone())
                    .unwrap_or_default(),
                sorties: stats,
                delivered,
                waiting,
                uncertain,
                without_report,
                wasted: task
                    .sorties
                    .iter()
                    .filter(|s| task.reports.iter().all(|r| r.sortie != s.id))
                    .filter(|s| Some(&s.id) != task.current_sortie.as_ref())
                    .count() as u64
                    + starts
                        .iter()
                        .filter(|(task_id, name)| {
                            task_id == &task.id && !task.sorties.iter().any(|s| &s.owner == name)
                        })
                        .count() as u64,
                partial_reports: None,
            }
        })
        .collect();
    tasks.sort_by(|a, b| a.task.cmp(&b.task));
    let mut gaps = Vec::new();
    for task in &journal.tasks {
        let mut sorties: Vec<_> = task.sorties.iter().collect();
        sorties.sort_by(|a, b| a.recorded_at.cmp(&b.recorded_at));
        for pair in sorties.windows(2) {
            let wait = task
                .reports
                .iter()
                .filter(|report| report.sortie == pair[0].id)
                .max_by(|a, b| a.recorded_at.cmp(&b.recorded_at))
                .filter(|report| report.outcome == Outcome::Waiting);
            if let Some(report) = wait {
                let seconds = match (seconds(&report.recorded_at), seconds(&pair[1].recorded_at)) {
                    (Some(end), Some(start)) => u64::try_from(start - end).ok(),
                    _ => None,
                };
                gaps.push(Gap {
                    task: task.id.clone(),
                    from_report: report.id.clone(),
                    to_sortie: pair[1].id.clone(),
                    seconds,
                });
            }
        }
    }
    gaps.sort_by(|a, b| a.task.cmp(&b.task).then(a.from_report.cmp(&b.from_report)));
    let sum = |field: fn(&TaskStats) -> u64| tasks.iter().map(field).sum::<u64>();
    Stats {
        observed_at: journal.observed_at.clone(),
        totals: Totals {
            tasks: tasks.len() as u64,
            sorties: sum(|t| t.sorties.len() as u64),
            delivered: sum(|t| t.delivered),
            waiting: sum(|t| t.waiting),
            uncertain: sum(|t| t.uncertain),
            without_report: sum(|t| t.without_report),
            wasted: sum(|t| t.wasted),
            partial_reports: None,
            wait_gaps: gaps.len() as u64,
        },
        week: week::project_events(journal, asked, events),
        tasks,
        gaps,
        tokens: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::types::{Expected, Report, Sortie, Task, TaskRevision};

    fn stamp(minute: u64) -> String {
        format!("2026-12-10T10:{minute:02}:00.000Z")
    }

    pub(super) fn task(
        sorties: Vec<(&str, u64)>,
        reports: Vec<(&str, &str, Outcome, &str, u64)>,
    ) -> Task {
        let basis = Expected {
            mission_revision: 1,
            revision: 1,
            generation: 0,
        };
        Task {
            id: "task-a".into(),
            mission: "mission-a".into(),
            state: crate::journal::generated::State {
                phase: crate::journal::generated::Phase::Ready,
                revision: 1,
                generation: 0,
            },
            current_sortie: None,
            latest_report: None,
            reference: None,
            repository: None,
            continues: None,
            revisions: vec![TaskRevision {
                revision: 1,
                mission_revision: 1,
                title: "Task A".into(),
                requirements: "Do it.".into(),
                consumer: "commander".into(),
                authority: "test".into(),
                reason: "test".into(),
                actor: "commander".into(),
                recorded_at: stamp(0),
            }],
            sorties: sorties
                .into_iter()
                .map(|(id, minute)| Sortie {
                    id: id.into(),
                    owner: "worker".into(),
                    basis,
                    recorded_at: stamp(minute),
                })
                .collect(),
            reports: reports
                .into_iter()
                .map(|(id, sortie, outcome, summary, minute)| Report {
                    id: id.into(),
                    sortie: sortie.into(),
                    basis,
                    actor: "worker".into(),
                    outcome,
                    summary: summary.into(),
                    resume_when: None,
                    evidence: vec![],
                    commit: None,
                    gate: None,
                    after: Vec::new(),
                    recorded_at: stamp(minute),
                })
                .collect(),
            assessments: vec![],
        }
    }

    #[test]
    fn an_unreported_sortie_has_no_reported_time() {
        let journal = Journal {
            schema: "ac.journal.v1",
            store: "test".into(),
            observed_at: stamp(59),
            missions: vec![],
            tasks: vec![task(vec![("take-1", 0)], vec![])],
            outcomes: vec![],
            entries: vec![],
        };
        let stats = project(&journal, &[], &[]);
        assert_eq!(stats.totals.sorties, 1);
        assert_eq!(stats.totals.without_report, 1);
        let sortie = &stats.tasks[0].sorties[0];
        assert_eq!(sortie.ended_by, None);
        assert_eq!(sortie.reported_at, None);
        assert_eq!(sortie.seconds, None);
        assert_eq!(stats.tokens, None);
    }

    #[test]
    fn a_wait_gap_ends_at_the_next_claim() {
        let journal = Journal {
            schema: "ac.journal.v1",
            store: "test".into(),
            observed_at: stamp(59),
            missions: vec![],
            tasks: vec![task(
                vec![("take-1", 0), ("take-2", 10)],
                vec![("wait-1", "take-1", Outcome::Waiting, "Need the answer.", 5)],
            )],
            outcomes: vec![],
            entries: vec![],
        };
        let stats = project(&journal, &[], &[]);
        assert_eq!(stats.tasks[0].waiting, 1);
        assert_eq!(stats.tasks[0].without_report, 1);
        assert_eq!(stats.gaps.len(), 1);
        assert_eq!(stats.gaps[0].from_report, "wait-1");
        assert_eq!(stats.gaps[0].to_sortie, "take-2");
        assert_eq!(stats.gaps[0].seconds, Some(300));
        assert_eq!(stats.tasks[0].sorties[0].seconds, Some(300));
    }

    #[test]
    fn free_text_cannot_establish_partial_completion() {
        let journal = Journal {
            schema: "ac.journal.v1",
            store: "test".into(),
            observed_at: stamp(59),
            missions: vec![],
            tasks: vec![task(
                vec![("take-1", 0)],
                vec![
                    (
                        "report-1",
                        "take-1",
                        Outcome::Delivered,
                        "미완 항목이 없고 모든 부분을 확인했습니다.",
                        5,
                    ),
                    ("report-2", "take-1", Outcome::Delivered, "All done.", 6),
                ],
            )],
            outcomes: vec![],
            entries: vec![],
        };
        let stats = project(&journal, &[], &[]);
        assert!(stats.tasks[0].partial_reports.is_none());
        assert!(stats.totals.partial_reports.is_none());
        // The latest linked report is the end kind.
        assert_eq!(
            stats.tasks[0].sorties[0].ended_by.as_deref(),
            Some("report")
        );
    }

    #[test]
    fn wasted_counts_no_report_sorties_and_never_took_starts() {
        let journal = Journal {
            schema: "ac.journal.v1",
            store: "test".into(),
            observed_at: stamp(59),
            missions: vec![],
            tasks: vec![task(
                vec![("take-1", 0), ("take-2", 10)],
                vec![("report-2", "take-2", Outcome::Delivered, "Done.", 12)],
            )],
            outcomes: vec![],
            entries: vec![],
        };
        let starts = vec![
            ("task-a".to_owned(), "worker".to_owned()),
            ("task-a".to_owned(), "ghost".to_owned()),
            ("task-missing".to_owned(), "ghost".to_owned()),
        ];
        let stats = project(&journal, &starts, &[]);
        assert_eq!(stats.tasks[0].without_report, 1);
        assert_eq!(stats.tasks[0].wasted, 2);
        assert_eq!(stats.totals.wasted, 2);
    }

    #[test]
    fn a_still_running_sortie_is_not_wasted() {
        let mut ended = task(
            vec![("take-1", 0), ("take-2", 10)],
            vec![("report-2", "take-2", Outcome::Delivered, "Done.", 12)],
        );
        ended.current_sortie = Some("take-1".to_owned());
        let journal = Journal {
            schema: "ac.journal.v1",
            store: "test".into(),
            observed_at: stamp(59),
            missions: vec![],
            tasks: vec![ended],
            outcomes: vec![],
            entries: vec![],
        };
        let stats = project(&journal, &[], &[]);
        assert_eq!(stats.tasks[0].without_report, 1);
        assert_eq!(stats.tasks[0].wasted, 0);
    }
}
