use super::super::*;
use super::{sample, until};

fn mission_of(w: &Workspace, task: &str) -> String {
    w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap()["mission"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn revision_of(w: &Workspace, mission: &str) -> u64 {
    w.show()["journal"]["missions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == mission)
        .unwrap()["revisions"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()["revision"]
        .as_u64()
        .unwrap()
}

pub(super) fn goal<'a>(view: &'a Value, mission: &str) -> &'a Value {
    view["goals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["mission"] == mission)
        .unwrap()
}

pub(super) fn take_report(w: &Workspace, key: &str, task: &str, actor: &str) {
    let expected = || thread(w, task)["basis"]["task"]["expected"].clone();
    let take = w.apply(
        &format!("{key}-take"),
        actor,
        json!({"operation":"take","task":task,"expected":expected()}),
    );
    let sortie = take["result"]["key"].as_str().unwrap().to_owned();
    w.apply(
        &format!("{key}-report"),
        actor,
        json!({"operation":"report","task":task,"expected":expected(),"sortie":sortie,"summary":"Delivered.","evidence":[{"reference":"fixture","observation":"Observed the result."}]}),
    );
}

pub(super) fn accept(w: &Workspace, key: &str, task: &str) {
    let expected = thread(w, task)["basis"]["task"]["expected"].clone();
    let report = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap()["latest_report"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        &format!("{key}-accept"),
        "commander",
        json!({"operation":"assess","task":task,"expected":expected,"report":report,"verdict":"accept","summary":"Checked.","evidence":[{"reference":"fixture","observation":"Counterexample: nothing delivered.\nRuled out by reading the result."}]}),
    );
}

pub(super) fn open_goal(w: &Workspace, key: &str, title: &str) -> (String, String) {
    let task = w.apply(
        key,
        "commander",
        json!({"operation":"open","title":title,"body":title,"requirements":"Deliver the outcome.","session":null,"consumer":"commander"}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let mission = mission_of(w, &task);
    (mission, task)
}

fn mixed_goal(w: &Workspace, main: &str) -> String {
    let mission = w.apply("mixed-goal", "worker-a", interpret(w, main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut accepted = work(w, main, &mission);
    accepted["title"] = json!("Accepted half");
    accepted["consumer"] = json!("commander");
    let accepted = w.apply("mixed-accepted", "worker-a", accepted)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut cancelled = work(w, main, &mission);
    cancelled["title"] = json!("Cancelled half");
    let cancelled = w.apply("mixed-cancelled", "worker-a", cancelled)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    take_report(w, "mixed-accepted", &accepted, "worker-a");
    accept(w, "mixed-accepted", &accepted);
    cancel(w, "cancel-mixed-half", &cancelled);
    mission
}

fn empty_goal(w: &Workspace, main: &str, key: &str, title: &str) -> String {
    let mut command = interpret(w, main);
    command["title"] = json!(title);
    command["intent"] = json!("Stop before work starts.");
    w.apply(key, "worker-a", command)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn documents(db: &Connection, table: &str) -> Vec<(String, String)> {
    let mut statement = db
        .prepare(&format!("SELECT id,document FROM {table} ORDER BY id"))
        .unwrap();
    statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn conclusion(
    w: &Workspace,
    mission: &str,
    mission_revision: u64,
    outcome: &str,
    evidence: Value,
) -> Value {
    let view = w.show();
    let work_key = goal(&view, mission)["work_key"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    json!({"operation":"conclude_goal","mission":mission,"mission_revision":mission_revision,"work_key":work_key,"outcome":outcome,"reason":"Verified the goal result against the original request.","evidence":evidence})
}

pub(super) fn conclude(w: &Workspace, key: &str, mission: &str, outcome: &str) -> Value {
    let request = conclusion(
        w,
        mission,
        revision_of(w, mission),
        outcome,
        json!([{"reference":"fixture","observation":"Checked the consumer result."}]),
    );
    w.apply(key, "commander", request)
}

fn fixture(w: &mut Workspace) -> (String, String, String, String, String) {
    let main = start(w);
    let (accepted, accepted_task) = open_goal(w, "goal-accepted", "Accepted work goal");
    take_report(w, "accepted", &accepted_task, "worker-a");
    accept(w, "accepted", &accepted_task);
    let (cancelled, cancelled_task) = open_goal(w, "goal-cancelled", "Cancelled work goal");
    cancel(w, "cancel-goal-task", &cancelled_task);
    let mixed = mixed_goal(w, &main);
    let empty = empty_goal(w, &main, "empty-goal", "Empty stopped goal");
    (main, accepted, cancelled, mixed, empty)
}

#[test]
fn finished_work_without_a_recorded_outcome_is_remaining_on_the_board_and_premortem() {
    let mut w = Workspace::new();
    let (main, accepted, cancelled, mixed, empty) = fixture(&mut w);
    let (unfinished, _) = open_goal(&w, "goal-unfinished", "Unfinished goal");
    let view = w.show();
    let short = super::observed::connected_status(&w, &main, "&read=summary");
    for (mission, awaiting) in [
        (&accepted, true),
        (&cancelled, true),
        (&mixed, true),
        (&empty, false),
        (&unfinished, false),
    ] {
        let rows = short["open_goals"].as_array().unwrap();
        let row = rows.iter().find(|g| g["mission"] == **mission).unwrap();
        assert_eq!(row["awaiting_outcome"] == true, awaiting, "{row}");
        let lines = short["board"].as_array().unwrap();
        let line = lines
            .iter()
            .find_map(|l| l.as_str().filter(|l| l.starts_with(&**mission)))
            .unwrap();
        assert_eq!(line.ends_with("awaiting goal outcome"), awaiting, "{line}");
    }
    for mission in [&accepted, &cancelled, &mixed, &empty, &unfinished] {
        let row = goal(&view, mission);
        assert_eq!(row["closed"], false, "{row}");
        assert!(row.get("outcome").is_none(), "{row}");
    }
    for mission in [&accepted, &cancelled, &mixed] {
        assert_eq!(goal(&view, mission)["awaiting_outcome"], true);
    }
    for mission in [&empty, &unfinished] {
        assert!(goal(&view, mission).get("awaiting_outcome").is_none());
    }
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    until("premortem registration", || {
        db.prepare("SELECT 1 FROM workspace_schedules WHERE device='goal-premortem'")
            .unwrap()
            .exists([])
            .unwrap()
            .then_some(())
    });
    let first = sample(&mut w, 1);
    for mission in [&accepted, &cancelled, &mixed] {
        assert_eq!(first["goals"][mission]["closed"], false, "{first}");
    }
    let second = sample(&mut w, 2);
    for mission in [&accepted, &cancelled, &mixed] {
        assert_eq!(second["goals"][mission]["closed"], false, "{second}");
    }
}

#[test]
fn intention_outcomes_close_empty_and_finished_goals_and_reject_invalid_requests() {
    let mut w = Workspace::new();
    let (_main, accepted, cancelled, mixed, empty) = fixture(&mut w);
    let (unfinished, unfinished_task) = open_goal(&w, "goal-unfinished", "Unfinished goal");
    let checked = json!([{"reference":"fixture","observation":"Checked."}]);
    w.reject(
        "conclude-unfinished",
        "commander",
        conclusion(&w, &unfinished, 1, "stopped", checked.clone()),
    );
    cancel(&w, "cancel-unfinished", &unfinished_task);
    w.reject(
        "conclude-empty-evidence",
        "commander",
        conclusion(&w, &empty, 1, "stopped", json!([])),
    );
    w.reject(
        "conclude-stale-revision",
        "commander",
        conclusion(&w, &empty, 9, "stopped", checked.clone()),
    );
    w.reject(
        "conclude-non-manager",
        "worker-b",
        conclusion(&w, &empty, 1, "stopped", checked.clone()),
    );
    w.reject(
        "conclude-legacy",
        "commander",
        conclusion(&w, &empty, 1, "legacy", checked.clone()),
    );
    conclude(&w, "achieve-accepted", &accepted, "achieved");
    conclude(&w, "stop-cancelled", &cancelled, "stopped");
    conclude(&w, "stop-mixed", &mixed, "stopped");
    conclude(&w, "stop-empty", &empty, "stopped");
    let view = w.show();
    for (mission, outcome) in [
        (&accepted, "achieved"),
        (&cancelled, "stopped"),
        (&mixed, "stopped"),
        (&empty, "stopped"),
    ] {
        let row = goal(&view, mission);
        assert_eq!(row["closed"], true, "{row}");
        assert_eq!(row["outcome"], outcome, "{row}");
    }
    assert_eq!(goal(&view, &unfinished)["closed"], false);
}

#[test]
fn changed_work_since_judgement_rejects_a_stale_work_key() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = open_goal(&w, "goal-stale-key", "Stale judgement goal");
    cancel(&w, "cancel-stale-task", &task);
    let stale = conclusion(
        &w,
        &mission,
        revision_of(&w, &mission),
        "stopped",
        json!([{"reference":"fixture","observation":"Checked before the new task."}]),
    );
    let mut next = work(&w, &main, &mission);
    next["title"] = json!("A new unjudged task");
    let extra = w.apply("new-unjudged", "worker-a", next)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    cancel(&w, "cancel-new-unjudged", &extra);
    w.reject("stale-work-key", "commander", stale);
    assert_eq!(goal(&w.show(), &mission)["closed"], false);
    conclude(&w, "fresh-work-key", &mission, "stopped");
    assert_eq!(goal(&w.show(), &mission)["outcome"], "stopped");
}

#[test]
fn reopening_or_extending_work_never_reuses_an_earlier_outcome() {
    let w = Workspace::new();
    let main = start(&w);
    let (accepted, accepted_task) = open_goal(&w, "goal-accepted", "Accepted work goal");
    take_report(&w, "accepted", &accepted_task, "worker-a");
    accept(&w, "accepted", &accepted_task);
    conclude(&w, "achieve", &accepted, "achieved");
    assert_eq!(goal(&w.show(), &accepted)["outcome"], "achieved");
    w.apply(
        "reopen",
        "commander",
        json!({"operation":"revise","task":accepted_task,"expected":thread(&w,&accepted_task)["basis"]["task"]["expected"],"title":"Recheck","requirements":"Check the result again.","consumer":"commander","reason":"The result needs another look."}),
    );
    assert_eq!(goal(&w.show(), &accepted)["closed"], false);
    take_report(&w, "recheck", &accepted_task, "worker-a");
    accept(&w, "recheck", &accepted_task);
    let view = w.show();
    assert_eq!(goal(&view, &accepted)["closed"], false, "{view}");
    assert!(goal(&view, &accepted).get("outcome").is_none());
    conclude(&w, "achieve-again", &accepted, "achieved");
    assert_eq!(goal(&w.show(), &accepted)["outcome"], "achieved");
    let (cancelled, cancelled_task) = open_goal(&w, "goal-cancelled", "Cancelled work goal");
    cancel(&w, "cancel-goal-task", &cancelled_task);
    conclude(&w, "stop-cancelled", &cancelled, "stopped");
    let mut next = work(&w, &main, &cancelled);
    next["title"] = json!("Follow-up under stopped goal");
    next["consumer"] = json!("commander");
    let follow = w.apply("follow-up", "worker-a", next)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    take_report(&w, "follow-up", &follow, "worker-a");
    accept(&w, "follow-up", &follow);
    let view = w.show();
    assert_eq!(goal(&view, &cancelled)["closed"], false, "{view}");
    assert!(goal(&view, &cancelled).get("outcome").is_none());
}

#[test]
fn migration_preserves_closed_goals_as_legacy_and_never_rewrites_old_documents() {
    let mut w = Workspace::new();
    let main = start(&w);
    let (accepted, accepted_task) = open_goal(&w, "goal-accepted", "Accepted work goal");
    take_report(&w, "accepted", &accepted_task, "worker-a");
    accept(&w, "accepted", &accepted_task);
    let (cancelled, cancelled_task) = open_goal(&w, "goal-cancelled", "Cancelled work goal");
    cancel(&w, "cancel-goal-task", &cancelled_task);
    let (unfinished, _) = open_goal(&w, "goal-unfinished", "Unfinished goal");
    let empty_mission = empty_goal(&w, &main, "empty-work-goal", "Truly empty goal");
    let before = w.show();
    let old_missions = before["journal"]["missions"].as_array().unwrap().clone();
    let old_tasks = before["journal"]["tasks"].as_array().unwrap().clone();
    let raw_db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let old_mission_bytes = documents(&raw_db, "missions");
    let old_task_bytes = documents(&raw_db, "tasks");
    w.stop();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("DROP TABLE mission_outcomes; PRAGMA user_version=28;")
        .unwrap();
    drop(db);
    w.start();
    let raw_db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(documents(&raw_db, "missions"), old_mission_bytes);
    assert_eq!(documents(&raw_db, "tasks"), old_task_bytes);
    drop(raw_db);
    let view = w.show();
    for mission in [&accepted, &cancelled] {
        let row = goal(&view, mission);
        assert_eq!(row["closed"], true, "{row}");
        assert_eq!(row["outcome"], "legacy", "{row}");
    }
    for mission in [&unfinished, &empty_mission] {
        let row = goal(&view, mission);
        assert_eq!(row["closed"], false, "{row}");
        assert!(row.get("outcome").is_none(), "{row}");
    }
    assert_eq!(view["journal"]["missions"], Value::Array(old_missions));
    assert_eq!(view["journal"]["tasks"], Value::Array(old_tasks));
    w.apply(
        "legacy-note",
        "commander",
        json!({"operation":"comment","thread":accepted_task,"body":"A note that does not reopen the accepted work."}),
    );
    let after_note = w.show();
    assert_eq!(goal(&after_note, &accepted)["closed"], true);
    assert_eq!(goal(&after_note, &accepted)["outcome"], "legacy");
    let mut next = work(&w, &main, &accepted);
    next["title"] = json!("New work under legacy goal");
    next["consumer"] = json!("commander");
    let follow = w.apply("legacy-follow", "worker-a", next)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    take_report(&w, "legacy-follow", &follow, "worker-a");
    accept(&w, "legacy-follow", &follow);
    let view = w.show();
    assert_eq!(goal(&view, &accepted)["closed"], false, "{view}");
    conclude(&w, "stop-legacy", &accepted, "stopped");
    let view = w.show();
    assert_eq!(goal(&view, &accepted)["closed"], true, "{view}");
    assert_eq!(goal(&view, &accepted)["outcome"], "stopped");
}

#[test]
fn revising_an_empty_stopped_goal_supersedes_its_outcome() {
    let w = Workspace::new();
    let main = start(&w);
    let empty = empty_goal(&w, &main, "empty-revised", "Empty stopped goal");
    conclude(&w, "stop-empty-revised", &empty, "stopped");
    assert_eq!(goal(&w.show(), &empty)["outcome"], "stopped");
    let mut revise = interpret(&w, &main);
    revise["mission"] = json!(empty);
    revise["mission_revision"] = json!(revision_of(&w, &empty));
    revise["title"] = json!("Empty goal with new intent");
    revise["intent"] = json!("A new unmet goal intent.");
    w.apply("revise-empty", "worker-a", revise);
    let view = w.show();
    assert_eq!(goal(&view, &empty)["closed"], false, "{view}");
    assert!(goal(&view, &empty).get("outcome").is_none());
}

#[test]
fn newly_recorded_outcome_is_sampled_once_even_without_a_prior_open_sample() {
    let mut w = Workspace::new();
    let main = start(&w);
    let (accepted, accepted_task) = open_goal(&w, "goal-accepted", "Accepted work goal");
    take_report(&w, "accepted", &accepted_task, "worker-a");
    accept(&w, "accepted", &accepted_task);
    let (cancelled, cancelled_task) = open_goal(&w, "goal-cancelled", "Cancelled work goal");
    cancel(&w, "cancel-goal-task", &cancelled_task);
    let other = empty_goal(&w, &main, "other-goal", "Remaining goal");
    conclude(&w, "achieve", &accepted, "achieved");
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    until("premortem registration", || {
        db.prepare("SELECT 1 FROM workspace_schedules WHERE device='goal-premortem'")
            .unwrap()
            .exists([])
            .unwrap()
            .then_some(())
    });
    let first = sample(&mut w, 1);
    assert_eq!(first["goals"][&accepted]["closed"], true, "{first}");
    assert_eq!(first["goals"][&accepted]["outcome"], "achieved", "{first}");
    assert!(first["goals"].get(&cancelled).is_some(), "{first}");
    assert_eq!(first["goals"][&cancelled]["closed"], false, "{first}");
    assert!(first["goals"].get(&other).is_some(), "{first}");
    let second = sample(&mut w, 2);
    assert!(second["goals"].get(&accepted).is_none(), "{second}");
    assert_eq!(second["goals"][&cancelled]["closed"], false, "{second}");
    assert_eq!(second["goals"][&other]["closed"], false, "{second}");
}

#[test]
fn outcome_between_samples_with_an_older_recorded_time_is_sampled_once() {
    let mut w = Workspace::new();
    let main = start(&w);
    let other = empty_goal(&w, &main, "steady", "Steady remaining goal");
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    until("premortem registration", || {
        db.prepare("SELECT 1 FROM workspace_schedules WHERE device='goal-premortem'")
            .unwrap()
            .exists([])
            .unwrap()
            .then_some(())
    });
    let first = sample(&mut w, 1);
    assert!(first["goals"].get(&other).is_some(), "{first}");
    let (mission, task) = open_goal(&w, "between-samples", "Concluded between samples");
    take_report(&w, "between", &task, "worker-a");
    accept(&w, "between", &task);
    conclude(&w, "between-outcome", &mission, "achieved");
    db.execute(
        "UPDATE mission_outcomes SET recorded_at='2000-01-01T00:00:00.000Z' WHERE mission=?1",
        [&mission],
    )
    .unwrap();
    let second = sample(&mut w, 2);
    assert_eq!(second["goals"][&mission]["closed"], true, "{second}");
    assert_eq!(second["goals"][&mission]["outcome"], "achieved", "{second}");
    let third = sample(&mut w, 3);
    assert!(third["goals"].get(&mission).is_none(), "{third}");
    assert!(third["goals"].get(&other).is_some(), "{third}");
}
