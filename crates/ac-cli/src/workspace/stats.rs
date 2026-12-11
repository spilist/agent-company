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
//! report's time, shown only for a waiting report followed by another sortie of the
//! same task. A partial report is a delivered report whose summary text marks itself
//! partial, incomplete or unmet (`부분`, `미완`, `미충족`); the marker is the rule,
//! not a judgement. A wasted session started but left nothing: either its
//! sortie has no report (`without_report`) or it never took the task at all
//! (a start in the worker ledger whose owner has no sortie on the task). A
//! session that took and reported is not wasted, even without a commit.
//! A still-running sortie is not counted until it ends; neither is a start
//! that still holds its slot. Only confirmed starts count as waste: a crash
//! between the window and its confirm leaves an invisible start. There is no
//! per-sortie token record in the
//! journal, so tokens are always
//! `null` and the page shows `기록 없음`.

use crate::journal::types::{Journal, Outcome};
use serde::Serialize;

/// Words that mark a delivered summary as partial, in the text the worker wrote.
pub const PARTIAL_MARKERS: [&str; 3] = ["부분", "미완", "미충족"];

/// An RFC 3339 UTC stamp like `2026-12-10T13:58:34.510Z` as seconds since the epoch.
pub(crate) fn seconds(at: &str) -> Option<i64> {
    let (date, time) = at.split_once('T')?;
    let mut days = date.split('-');
    let year: i64 = days.next()?.parse().ok()?;
    let month: i64 = days.next()?.parse().ok()?;
    let day: i64 = days.next()?.parse().ok()?;
    let clock = time.trim_end_matches('Z');
    let mut parts = clock.split(':');
    let hour: i64 = parts.next()?.parse().ok()?;
    let minute: i64 = parts.next()?.parse().ok()?;
    let second: i64 = parts.next()?.split('.').next()?.parse().ok()?;
    let adjusted = if month <= 2 { year - 1 } else { year };
    let era = if adjusted >= 0 {
        adjusted
    } else {
        adjusted - 399
    } / 400;
    let year_of_era = adjusted - era * 400;
    let shifted = (month + 9) % 12;
    let day_of_year = (153 * shifted + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146097 + day_of_era - 719468;
    Some(days * 86400 + hour * 3600 + minute * 60 + second)
}

/// Whether a delivered summary marks itself partial, incomplete or unmet.
fn partial(summary: &str) -> bool {
    PARTIAL_MARKERS
        .iter()
        .any(|marker| summary.contains(marker))
}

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
    /// Wasted sessions: ended sorties with no report plus starts that ended
    /// without taking the task.
    pub wasted: u64,
    /// Delivered reports whose summary marks itself partial, by report id.
    pub partial_reports: Vec<String>,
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
    /// Wasted sessions: ended sorties with no report plus starts that ended
    /// without taking the task.
    pub wasted: u64,
    pub partial_reports: u64,
    pub wait_gaps: u64,
}

#[derive(Serialize)]
pub struct Stats {
    pub observed_at: String,
    pub tasks: Vec<TaskStats>,
    pub gaps: Vec<Gap>,
    pub totals: Totals,
    /// No per-sortie token record exists in the journal; the page shows `기록 없음`.
    pub tokens: Option<String>,
}

/// The statistics of the journal as shown, sorted by task id and sortie claim time.
/// `starts` is the worker start ledger `(task, session name)`; a start with no
/// sortie on its task never took it and counts as wasted.
pub fn project(journal: &Journal, starts: &[(String, String)]) -> Stats {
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
            let mut partial_reports = Vec::new();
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
                for report in &reports {
                    if report.outcome == Outcome::Delivered && partial(&report.summary) {
                        partial_reports.push(report.id.clone());
                    }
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
                // Wasted counts only ended sorties: a still-running sortie has
                // no report yet by definition, not by waste.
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
                partial_reports,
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
                .filter(|report| report.outcome == Outcome::Waiting)
                .max_by(|a, b| a.recorded_at.cmp(&b.recorded_at));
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
            partial_reports: sum(|t| t.partial_reports.len() as u64),
            wait_gaps: gaps.len() as u64,
        },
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

    fn task(sorties: Vec<(&str, u64)>, reports: Vec<(&str, &str, Outcome, &str, u64)>) -> Task {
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
            entries: vec![],
        };
        let stats = project(&journal, &[]);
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
            entries: vec![],
        };
        let stats = project(&journal, &[]);
        assert_eq!(stats.tasks[0].waiting, 1);
        assert_eq!(stats.tasks[0].without_report, 1);
        assert_eq!(stats.gaps.len(), 1);
        assert_eq!(stats.gaps[0].from_report, "wait-1");
        assert_eq!(stats.gaps[0].to_sortie, "take-2");
        assert_eq!(stats.gaps[0].seconds, Some(300));
        assert_eq!(stats.tasks[0].sorties[0].seconds, Some(300));
    }

    #[test]
    fn only_marked_delivered_summaries_count_as_partial() {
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
                        "부분 구현을 커밋했습니다.",
                        5,
                    ),
                    ("report-2", "take-1", Outcome::Delivered, "All done.", 6),
                ],
            )],
            entries: vec![],
        };
        let stats = project(&journal, &[]);
        assert_eq!(stats.tasks[0].partial_reports, ["report-1"]);
        assert_eq!(stats.totals.partial_reports, 1);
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
            entries: vec![],
        };
        // take-1 (owner "worker") never reported; take-2 reported; "ghost"
        // started on task-a but took nothing.
        let starts = vec![
            ("task-a".to_owned(), "worker".to_owned()),
            ("task-a".to_owned(), "ghost".to_owned()),
            ("task-missing".to_owned(), "ghost".to_owned()),
        ];
        let stats = project(&journal, &starts);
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
        // take-1 is the live sortie: no report yet, but not wasted.
        ended.current_sortie = Some("take-1".to_owned());
        let journal = Journal {
            schema: "ac.journal.v1",
            store: "test".into(),
            observed_at: stamp(59),
            missions: vec![],
            tasks: vec![ended],
            entries: vec![],
        };
        let stats = project(&journal, &[]);
        assert_eq!(stats.tasks[0].without_report, 1);
        assert_eq!(stats.tasks[0].wasted, 0);
    }
}
