use super::step::step;
use super::{Application, Result, Work, checkout, checks, queue, repair};
use crate::{credentials, journal, lifecycle, repositories, storage};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::{fs, path::Path, time::Duration};

fn failed_gate(db: &Connection, report: &str) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT observation FROM workspace_report_gates WHERE report=?1 AND status='fail'",
            [report],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten())
}

pub(super) fn request_gate_retry(
    db: &Connection,
    app: Application,
    actor: &str,
    work: &Work,
    item: &Value,
) -> Result<bool> {
    let Work { report, commit, .. } = work;
    let Some(observed) = failed_gate(db, report)? else {
        return Ok(false);
    };
    if queue::mode_of(item).is_none() {
        return Ok(false);
    }
    let text = format!(
        "보고 {report}의 게이트가 실패했습니다: {observed} 같은 커밋 {commit}에서 전체 검증을 다시 실행하고 통과한 결과를 새 보고로 남겨 주세요. 자동 재검증은 이 커밋에 한 번만 시도합니다."
    );
    let spent = format!(
        "보고 {report}의 게이트가 같은 커밋 {commit}에서 다시 실패했습니다: {observed} 자동 재검증은 커밋마다 한 번이라 다시 요청하지 않습니다. 실패를 고친 새 커밋으로 보고하거나, 같은 실패가 되풀이되는 까닭을 메인에게 알려 주세요."
    );
    repair::gate_retry(db, app, actor, work, text, spent)
}

fn arrival_block_reason(main: &Result<String>, block: &Value) -> Option<String> {
    match (main, block["base"].as_str()) {
        (Ok(main), Some(base)) if main == base => None,
        (Ok(_), Some(_)) => Some("main moved".to_owned()),
        (Ok(_), None) => Some("Block lacks its base".to_owned()),
        (Err(error), _) => Some(error.to_string()),
    }
}

fn arrival_authority(db: &Connection, actor: &str, work: &Work) -> Result<()> {
    if queue::manages(db, actor, &work.task)? {
        return Ok(());
    }
    Err("Arrival requires task management authority".into())
}

struct ArrivalCheck<'a> {
    actor: &'a str,
    checkout: &'a Path,
    main: Result<String>,
}

/// Prefer an active reservation across restarts, including while the install unit runs.
fn tick(
    app: Application,
    token: &str,
    hold: &mut Option<String>,
    checked: Option<&ArrivalCheck<'_>>,
) -> Result<Option<Duration>> {
    let root = app.root;
    let actor =
        credentials::authenticate(root, token)?.ok_or("Invalid landing supervisor credential")?;
    let handoff = if checked.is_none() {
        super::handoff::pass(app, &actor, &|| crate::worker::holdings::held_saved(root))
    } else {
        Vec::new()
    };
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    if !lifecycle::officer_is(&tx, &actor)? || checked.is_some_and(|check| check.actor != actor) {
        return Err(
            "Landing supervisor credential must be the current main or unlocked stand-in".into(),
        );
    }
    tx.execute_batch("CREATE TABLE IF NOT EXISTS landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN ('active','done','retry'))) STRICT;")?;
    // Receipts carried through shipping persist here past the pass that observed them.
    // Older stores already have the table without these columns.
    let _ = tx.execute_batch("ALTER TABLE landing_progress ADD COLUMN review_commit TEXT;");
    let _ = tx.execute_batch("ALTER TABLE landing_progress ADD COLUMN review_receipt TEXT;");
    checks::prepare_turns(&tx)?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS landing_install_fence(task TEXT PRIMARY KEY, report TEXT NOT NULL, merged_commit TEXT NOT NULL) STRICT;
        CREATE TRIGGER IF NOT EXISTS landing_fence_task_update BEFORE UPDATE ON tasks WHEN EXISTS(SELECT 1 FROM landing_install_fence WHERE task=OLD.id) BEGIN SELECT RAISE(ABORT,'Task installation is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_task_delete BEFORE DELETE ON tasks WHEN EXISTS(SELECT 1 FROM landing_install_fence WHERE task=OLD.id) BEGIN SELECT RAISE(ABORT,'Task installation is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_mission_update BEFORE UPDATE ON missions WHEN EXISTS(SELECT 1 FROM tasks JOIN landing_install_fence f ON f.task=tasks.id WHERE tasks.mission=OLD.id) BEGIN SELECT RAISE(ABORT,'Task installation is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_mission_delete BEFORE DELETE ON missions WHEN EXISTS(SELECT 1 FROM tasks JOIN landing_install_fence f ON f.task=tasks.id WHERE tasks.mission=OLD.id) BEGIN SELECT RAISE(ABORT,'Task installation is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_main_update_v2 BEFORE UPDATE ON workspace_commissions WHEN (OLD.role='main' OR OLD.session=(SELECT session FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL)) AND EXISTS(SELECT 1 FROM landing_install_fence) BEGIN SELECT RAISE(ABORT,'Main authority is held while landing is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_main_delete_v2 BEFORE DELETE ON workspace_commissions WHEN (OLD.role='main' OR OLD.session=(SELECT session FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL)) AND EXISTS(SELECT 1 FROM landing_install_fence) BEGIN SELECT RAISE(ABORT,'Main authority is held while landing is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_grant_update BEFORE UPDATE ON workspace_grants WHEN OLD.session=(SELECT session FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL) AND EXISTS(SELECT 1 FROM landing_install_fence) BEGIN SELECT RAISE(ABORT,'Main authority is held while landing is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_grant_delete BEFORE DELETE ON workspace_grants WHEN OLD.session=(SELECT session FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL) AND EXISTS(SELECT 1 FROM landing_install_fence) BEGIN SELECT RAISE(ABORT,'Main authority is held while landing is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_stand_in_grant_update BEFORE UPDATE ON workspace_grants WHEN (EXISTS(SELECT 1 FROM json_each(OLD.document,'$.capabilities') WHERE value='stand_in') OR EXISTS(SELECT 1 FROM json_each(NEW.document,'$.capabilities') WHERE value='stand_in')) AND EXISTS(SELECT 1 FROM landing_install_fence) BEGIN SELECT RAISE(ABORT,'Officer authority is held while landing is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_stand_in_grant_delete BEFORE DELETE ON workspace_grants WHEN EXISTS(SELECT 1 FROM json_each(OLD.document,'$.capabilities') WHERE value='stand_in') AND EXISTS(SELECT 1 FROM landing_install_fence) BEGIN SELECT RAISE(ABORT,'Officer authority is held while landing is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_stand_in_grant_insert BEFORE INSERT ON workspace_grants WHEN EXISTS(SELECT 1 FROM json_each(NEW.document,'$.capabilities') WHERE value='stand_in') AND EXISTS(SELECT 1 FROM landing_install_fence) BEGIN SELECT RAISE(ABORT,'Officer authority is held while landing is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_stand_in_setting_update BEFORE UPDATE ON workspace_settings WHEN (OLD.key GLOB 'stand_in_unlocked:*' OR NEW.key GLOB 'stand_in_unlocked:*' OR OLD.key GLOB 'stand_in_unlocked_at:*' OR NEW.key GLOB 'stand_in_unlocked_at:*') AND EXISTS(SELECT 1 FROM landing_install_fence) BEGIN SELECT RAISE(ABORT,'Officer authority is held while landing is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_stand_in_setting_delete BEFORE DELETE ON workspace_settings WHEN (OLD.key GLOB 'stand_in_unlocked:*' OR OLD.key GLOB 'stand_in_unlocked_at:*') AND EXISTS(SELECT 1 FROM landing_install_fence) BEGIN SELECT RAISE(ABORT,'Officer authority is held while landing is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_stand_in_setting_insert BEFORE INSERT ON workspace_settings WHEN (NEW.key GLOB 'stand_in_unlocked:*' OR NEW.key GLOB 'stand_in_unlocked_at:*') AND EXISTS(SELECT 1 FROM landing_install_fence) BEGIN SELECT RAISE(ABORT,'Officer authority is held while landing is in flight'); END;")?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS landing_rerun(task TEXT PRIMARY KEY, report TEXT NOT NULL, head TEXT NOT NULL) STRICT;")?;
    tx.execute_batch(
        "CREATE VIEW IF NOT EXISTS landing_last_manager AS
           SELECT MIN(m.id) AS grant_id FROM landing_install_fence f
           JOIN workspace_grants g ON g.revoked_at IS NULL
           JOIN workspace_settings s ON s.key='stand_in_unlocked:'||g.id AND s.value=1
           JOIN workspace_grants m ON m.session=g.session AND m.revoked_at IS NULL
           WHERE NOT EXISTS(SELECT 1 FROM workspace_commissions WHERE role='main'
                            AND revoked_at IS NULL AND session IS NOT NULL)
             AND json_extract(g.document,'$.scope.kind')='company'
             AND EXISTS(SELECT 1 FROM json_each(g.document,'$.capabilities') WHERE value='stand_in')
             AND EXISTS(SELECT 1 FROM json_each(m.document,'$.capabilities') WHERE value='manage')
             AND (json_extract(m.document,'$.scope.kind')='company' OR
                  (json_extract(m.document,'$.scope.kind')='target' AND
                   json_extract(m.document,'$.scope.key')='task:'||f.task))
           GROUP BY f.task HAVING COUNT(*)=1;
         CREATE TRIGGER IF NOT EXISTS landing_last_manager_update BEFORE UPDATE ON workspace_grants
           WHEN OLD.id IN (SELECT grant_id FROM landing_last_manager)
           BEGIN SELECT RAISE(ABORT,'Task management is held while landing is in flight'); END;
         CREATE TRIGGER IF NOT EXISTS landing_last_manager_delete BEFORE DELETE ON workspace_grants
           WHEN OLD.id IN (SELECT grant_id FROM landing_last_manager)
           BEGIN SELECT RAISE(ABORT,'Task management is held while landing is in flight'); END;",
    )?;
    let _ = tx.execute_batch("ALTER TABLE landing_rerun ADD COLUMN run TEXT;");
    let _ = tx.execute_batch("ALTER TABLE landing_rerun ADD COLUMN asked INTEGER;");
    tx.execute_batch("CREATE TABLE IF NOT EXISTS landing_conflict_rounds(task TEXT PRIMARY KEY, rounds INTEGER NOT NULL) STRICT;
        CREATE TABLE IF NOT EXISTS landing_review_rounds(task TEXT PRIMARY KEY, rounds INTEGER NOT NULL) STRICT;
        CREATE TABLE IF NOT EXISTS landing_gate_retry(task TEXT NOT NULL, commit_oid TEXT NOT NULL, attempts INTEGER NOT NULL, PRIMARY KEY(task,commit_oid)) STRICT;")?;
    let scope = queue::scope(&tx)?;
    let mains = crate::lifecycle::Mains::read(&tx)?;
    let mut candidates = Vec::new();
    // A notice that cannot be written never stops the queue; it is reported like a hold.
    let mut untold = Vec::new();
    {
        let mut rows = tx.prepare(
            "SELECT document FROM tasks WHERE json_extract(document,'$.state.phase')='reported'",
        )?;
        for row in rows.query_map([], |r| r.get::<_, String>(0))? {
            let task: Value = serde_json::from_str(&row?)?;
            if repositories::task_repository(&tx, &task).ok().as_ref() != Some(&scope.slug) {
                continue;
            }
            let (Some(id), Some(report)) = (task["id"].as_str(), task["latest_report"].as_str())
            else {
                continue;
            };
            let Some(item) = task["reports"].as_array().and_then(|reports| {
                reports
                    .iter()
                    .find(|item| item["id"] == report && item["outcome"] == "delivered")
            }) else {
                continue;
            };
            let Some(commit) = item["commit"].as_str() else {
                continue;
            };
            let work = Work {
                task: id.into(),
                report: report.into(),
                commit: commit.into(),
            };
            tx.execute_batch("SAVEPOINT reconcile_retry")?;
            let status = match repair::progress(&tx, app, &actor, &work) {
                Ok(status) => status,
                Err(error) => {
                    tx.execute_batch("ROLLBACK TO reconcile_retry; RELEASE reconcile_retry")?;
                    untold.push(format!(
                        "Landing progress for report {report} held. {error}"
                    ));
                    continue;
                }
            };
            tx.execute_batch("RELEASE reconcile_retry")?;
            if status.as_deref() == Some("retry") {
                continue;
            }
            if !queue::eligible(&tx, item)? {
                if request_gate_retry(&tx, app, &actor, &work, item)? {
                    untold.push(format!(
                        "Report {report} gate failed; automatic verification retry requested for commit {commit}"
                    ));
                }
                continue;
            }
            if !queue::pending(status.as_deref()) {
                if status.as_deref() == Some("done")
                    && let Err(error) = super::notice::installed(&tx, &mains, &actor, &task, &work)
                {
                    untold.push(format!(
                        "Assessment notice for report {report} not recorded. {error}"
                    ));
                }
                continue;
            }
            candidates.push((item["recorded_at"].as_str().unwrap_or("").to_owned(), work));
        }
    }
    candidates.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.report.cmp(&b.1.report)));
    let seen: Vec<(String, String)> = candidates
        .iter()
        .map(|(_, w)| (w.task.clone(), w.report.clone()))
        .collect();
    let olds = tx
        .prepare("SELECT task,report FROM landing_progress WHERE status='active'")?
        .query_map([], |r| {
            Ok(Work {
                task: r.get(0)?,
                report: r.get(1)?,
                commit: String::new(),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut withdrawn = Vec::new();
    for old in olds {
        if seen
            .iter()
            .any(|(task, report)| *task == old.task && *report == old.report)
        {
            continue;
        }
        if super::block::fenced(&tx, &old)?.is_some() {
            tx.commit()?;
            return Err(
                "Stale report has an uncertain installation; reconcile its unit before continuing"
                    .into(),
            );
        }
        if !super::lanes::orphaned(&tx, &old, &mut candidates, &mut withdrawn)? {
            tx.execute(
                "DELETE FROM landing_progress WHERE task=?1 AND report=?2 AND status='active'",
                params![old.task, old.report],
            )?;
        }
    }
    let mut pass = checks::Pass::default();
    pass.reasons.extend(untold);
    pass.reasons.extend(handoff);
    checks::prepare(&tx)?;
    let checkout = checkout::primary()?;
    if checked.is_some_and(|check| check.checkout != checkout) {
        return Err("Arrival checkout changed during main check".into());
    }
    let held = checkout.join(checkout::PENDING).try_exists()?;
    let installing = super::installer::reserved(root).try_exists()?;
    checks::recover(&tx, &candidates, held, installing)?;
    // An unreadable saved check is held by selection; for the bound it counts as awaiting.
    pass.survey(
        candidates
            .iter()
            .map(|(_, work)| {
                let check = checks::snapshot(&tx, work)
                    .unwrap_or_else(|_| serde_json::json!({"ready": false}));
                (work.clone(), check)
            })
            .collect(),
    );
    let arrival = super::arrival::required(root)?;
    let main = super::notice::Main::new();
    let mut blockers = std::collections::BTreeMap::new();
    let waiting = candidates.clone();
    let mut visited = std::collections::BTreeSet::new();
    let holds = super::lanes::select(
        &tx,
        &mut candidates,
        held || installing,
        super::lanes::single_lane()?,
        |work, check| {
            visited.insert(work.report.clone());
            match pass
                .priority(Some(&tx), root, &actor, work, check)
                .and_then(|rank| {
                    if !arrival || matches!(rank, checks::Priority::Parked(_)) {
                        return Ok(rank);
                    }
                    arrival_authority(&tx, &actor, work)?;
                    if let Some(block) = super::arrival::stage(
                        &tx,
                        root,
                        &checkout,
                        work,
                        super::notice::fetched(&main).ok(),
                    )? {
                        blockers.insert(work.report.clone(), (work.clone(), block));
                        return Ok(checks::Priority::Parked(None));
                    }
                    Ok(rank)
                }) {
                Ok(rank) => rank,
                Err(error) => {
                    pass.reasons
                        .push(format!("Queue report {} held. {error}", work.report));
                    checks::Priority::Parked(None)
                }
            }
        },
    )?;
    pass.reasons.extend(holds);
    for (_, work) in waiting.iter().filter(|(_, work)| {
        arrival
            && !visited.contains(&work.report)
            && !candidates
                .iter()
                .any(|(_, owner)| owner.report == work.report)
    }) {
        let next = arrival_authority(&tx, &actor, work).and_then(|()| {
            let check = checks::snapshot(&tx, work)?;
            if check["publishing"] == true {
                return Ok(None);
            }
            let rank = pass.priority(None, root, &actor, work, &check)?;
            if matches!(rank, checks::Priority::Parked(_)) {
                return Ok(None);
            }
            let base = super::notice::fetched(&main).ok();
            super::arrival::off_lane(&tx, root, &checkout, work, base)
        });
        match next {
            Ok(Some(block)) => {
                blockers.insert(work.report.clone(), (work.clone(), block));
            }
            Ok(None) => (),
            Err(error) => pass
                .reasons
                .push(format!("Queue report {} held. {error}", work.report)),
        }
    }
    for (work, block) in blockers.into_values() {
        let Some(check) = checked else {
            tx.rollback()?;
            let check = ArrivalCheck {
                actor: &actor,
                checkout: &checkout,
                main: super::arrival::remote_main(&checkout),
            };
            return tick(app, token, hold, Some(&check));
        };
        if let Some(why) = arrival_block_reason(&check.main, &block) {
            pass.reasons.push(format!(
                "Queue report {} waits. Arrival block is not current. {why}",
                work.report
            ));
            continue;
        }
        repair::review_comment(&tx, app, &actor, &work, &block)?;
        super::step::retry(&tx, app, &actor, &work, &block)?;
    }
    tx.commit()?;
    super::lanes::stop_withdrawn(&db, root, withdrawn, &mut pass)?;
    for (_, work) in candidates {
        if let Err(error) = step(app, token, &actor, &work, &mut pass) {
            pass.reasons
                .push(format!("Queue report {} held. {error}", work.report));
        }
        if super::step::merging(root) {
            break;
        }
    }
    pass.reasons.extend(super::retire::sweep(root, &seen));
    if !pass.reasons.is_empty() {
        *hold = Some(pass.reasons.join("\n"));
    }
    Ok(Some(if pass.rescan {
        Duration::ZERO
    } else {
        Duration::from_secs(5)
    }))
}

pub fn configured(app: Application, last_hold: &mut Option<String>) -> Result<Option<Duration>> {
    let root = app.root;
    if std::env::var_os("AC_LANDING_PROVIDER").is_none() {
        return Ok(Some(Duration::MAX));
    }
    if !queue::enabled() {
        return Err("Landing serves only the ac queue: set AC_LANDING_PROVIDER, AC_LANDING_GITHUB_REPO, AC_LANDING_GITHUB_SLUG and AC_LANDING_MANAGED_INSTALL as Provider.md lists them".into());
    }
    let Some((_, key)) = crate::credentials::officer_key(root)? else {
        return Ok(Some(Duration::MAX));
    };
    let token = fs::read_to_string(key)?;
    let token = token.trim();
    // Cover selection through cleanup, including the gap between SQLite and the Git hold.
    let _lock = super::lock(root)?;
    let mut hold = None;
    let result = tick(app, token, &mut hold, None);
    if hold != *last_hold {
        if let Some(reason) = &hold {
            eprintln!("{reason}");
        }
        *last_hold = hold;
    }
    result
}

#[cfg(test)]
#[path = "supervisor_tests.rs"]
mod tests;
