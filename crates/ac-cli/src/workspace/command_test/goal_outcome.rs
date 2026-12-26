use super::super::*;
use super::sample;

fn object(result: Value) -> String {
    result["result"]["object"].as_str().unwrap().to_owned()
}

pub(super) fn goal<'a>(view: &'a Value, mission: &str) -> &'a Value {
    found(view, "goals", "mission", mission)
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
    let report = found(&w.show()["journal"], "tasks", "id", task)["latest_report"].clone();
    w.apply(
        &format!("{key}-accept"),
        "commander",
        json!({"operation":"assess","task":task,"expected":expected,"report":report,"verdict":"accept","summary":"Checked.","evidence":[{"reference":"fixture","observation":"Counterexample: nothing delivered.\nRuled out by reading the result."}]}),
    );
}

pub(super) fn open_goal(w: &Workspace, key: &str, title: &str) -> (String, String) {
    let task = object(w.apply(
        key,
        "commander",
        json!({"operation":"open","title":title,"body":title,"requirements":"Deliver the outcome.","session":null,"consumer":"commander"}),
    ));
    let mission = found(&w.show()["journal"], "tasks", "id", &task)["mission"].clone();
    (mission.as_str().unwrap().to_owned(), task)
}

fn accepted_goal(w: &Workspace, key: &str) -> (String, String) {
    let (mission, task) = open_goal(w, key, key);
    take_report(w, key, &task, "worker-a");
    accept(w, key, &task);
    (mission, task)
}

fn cancelled_goal(w: &Workspace, key: &str) -> String {
    let (mission, task) = open_goal(w, key, key);
    cancel(w, &format!("{key}-cancel"), &task);
    mission
}

fn empty_goal(w: &Workspace, main: &str, key: &str) -> String {
    let mut command = interpret(w, main);
    command["title"] = json!(key);
    object(w.apply(key, "worker-a", command))
}

fn extend(w: &Workspace, main: &str, mission: &str, key: &str, accepted: bool) {
    let mut next = work(w, main, mission);
    next["title"] = json!(key);
    next["consumer"] = json!("commander");
    let task = object(w.apply(key, "worker-a", next));
    if accepted {
        take_report(w, key, &task, "worker-a");
        accept(w, key, &task);
    } else {
        cancel(w, &format!("{key}-cancel"), &task);
    }
}

fn open_without_outcome(w: &Workspace, mission: &str) {
    let view = w.show();
    let row = goal(&view, mission);
    assert_eq!(row["closed"], false, "{row}");
    assert!(row.get("outcome").is_none(), "{row}");
}

fn closed_as(w: &Workspace, mission: &str, outcome: &str) {
    let view = w.show();
    let row = goal(&view, mission);
    assert_eq!(row["closed"], true, "{row}");
    assert_eq!(row["outcome"], outcome, "{row}");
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

fn conclusion(w: &Workspace, mission: &str, outcome: &str) -> Value {
    let view = w.show();
    let revisions = &found(&view["journal"], "missions", "id", mission)["revisions"];
    json!({"operation":"conclude_goal","mission":mission,"mission_revision":revisions.as_array().unwrap().len(),"work_key":goal(&view, mission)["work_key"],"outcome":outcome,"reason":"Verified the goal result against the original request.","evidence":[{"reference":"fixture","observation":"Checked the consumer result."}]})
}

pub(super) fn conclude(w: &Workspace, key: &str, mission: &str, outcome: &str) {
    w.apply(key, "commander", conclusion(w, mission, outcome));
    closed_as(w, mission, outcome);
}

#[test]
fn finished_goals_await_an_outcome_and_only_a_checked_one_closes_them_and_frees_room() {
    let w = Workspace::new();
    let main = start(&w);
    let accepted = accepted_goal(&w, "accepted").0;
    let cancelled = cancelled_goal(&w, "cancelled");
    let mixed = empty_goal(&w, &main, "mixed");
    extend(&w, &main, &mixed, "accepted-half", true);
    extend(&w, &main, &mixed, "cancelled-half", false);
    let empty = empty_goal(&w, &main, "empty");
    let (unfinished, _) = open_goal(&w, "unfinished", "Unfinished goal");
    let view = w.show();
    let short = super::observed::connected_status(&w, &main, "&read=summary");
    let standing = [
        (&accepted, true),
        (&cancelled, true),
        (&mixed, true),
        (&empty, false),
        (&unfinished, false),
    ];
    for (mission, awaiting) in standing {
        open_without_outcome(&w, mission);
        for row in [
            goal(&view, mission),
            found(&short, "open_goals", "mission", mission),
        ] {
            assert_eq!(row["awaiting_outcome"] == true, awaiting, "{row}");
        }
        let line = short["board"]
            .as_array()
            .unwrap()
            .iter()
            .find_map(|l| l.as_str().filter(|l| l.starts_with(&**mission)))
            .unwrap();
        assert_eq!(line.ends_with("awaiting goal outcome"), awaiting, "{line}");
    }

    let limit = json!({"operation":"wip","limit":5,"reason":"Fill the limit"});
    w.apply("limit", "commander", limit);
    let refused = w
        .command("one-more", "worker-a", interpret(&w, &main))
        .output()
        .unwrap();
    assert!(!refused.status.success());
    let message = String::from_utf8(refused.stderr).unwrap();
    assert!(message.contains("`conclude_goal`"), "{message}");
    for (mission, named) in standing {
        assert_eq!(message.contains(&**mission), named, "{mission}: {message}");
    }
    w.reject(
        "unfinished-goal",
        "commander",
        conclusion(&w, &unfinished, "stopped"),
    );
    let valid = conclusion(&w, &empty, "stopped");
    w.reject("not-manager", "worker-b", valid.clone());
    for (field, value) in [
        ("evidence", json!([])),
        ("mission_revision", json!(9)),
        ("outcome", json!("legacy")),
    ] {
        let mut wrong = valid.clone();
        wrong[field] = value;
        w.reject(&format!("wrong-{field}"), "commander", wrong);
    }
    conclude(&w, "achieve-accepted", &accepted, "achieved");
    for (key, mission) in [("c", &cancelled), ("m", &mixed), ("e", &empty)] {
        conclude(&w, &format!("stop-{key}"), mission, "stopped");
    }
    open_without_outcome(&w, &unfinished);
    w.apply("one-more-again", "worker-a", interpret(&w, &main));
}

#[test]
fn changed_work_or_intent_never_reuses_an_earlier_judgement() {
    let w = Workspace::new();
    let main = start(&w);
    let extended = cancelled_goal(&w, "extended");
    let stale = conclusion(&w, &extended, "stopped");
    extend(&w, &main, &extended, "unjudged", false);
    w.reject("stale-work-key", "commander", stale);
    conclude(&w, "stop-extended", &extended, "stopped");
    extend(&w, &main, &extended, "follow-up", true);
    open_without_outcome(&w, &extended);

    let (reopened, task) = accepted_goal(&w, "reopened");
    conclude(&w, "achieve", &reopened, "achieved");
    w.apply(
        "reopen",
        "commander",
        json!({"operation":"revise","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"title":"Recheck","requirements":"Check the result again.","consumer":"commander","reason":"The result needs another look."}),
    );
    open_without_outcome(&w, &reopened);
    take_report(&w, "recheck", &task, "worker-a");
    accept(&w, "recheck", &task);
    open_without_outcome(&w, &reopened);
    conclude(&w, "achieve-again", &reopened, "achieved");

    let empty = empty_goal(&w, &main, "empty");
    conclude(&w, "stop-empty", &empty, "stopped");
    let mut revise = interpret(&w, &main);
    revise["mission"] = json!(empty);
    revise["mission_revision"] = json!(1);
    revise["intent"] = json!("A new unmet goal intent.");
    w.apply("revise-empty", "worker-a", revise);
    open_without_outcome(&w, &empty);
}

#[test]
fn migration_preserves_closed_goals_as_legacy_and_never_rewrites_old_documents() {
    let mut w = Workspace::new();
    let main = start(&w);
    let (accepted, task) = accepted_goal(&w, "accepted");
    let cancelled = cancelled_goal(&w, "cancelled");
    let (unfinished, _) = open_goal(&w, "unfinished", "Unfinished goal");
    let empty = empty_goal(&w, &main, "empty");
    let shown = |w: &Workspace| {
        let journal = &w.show()["journal"];
        [journal["missions"].clone(), journal["tasks"].clone()]
    };
    let before = shown(&w);
    w.stop();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let stored = || [documents(&db, "missions"), documents(&db, "tasks")];
    let old = stored();
    db.execute_batch("DROP TABLE mission_outcomes; PRAGMA user_version=28;")
        .unwrap();
    w.start();
    assert_eq!(stored(), old);
    assert_eq!(shown(&w), before);
    for mission in [&accepted, &cancelled] {
        closed_as(&w, mission, "legacy");
    }
    for mission in [&unfinished, &empty] {
        open_without_outcome(&w, mission);
    }
    w.apply(
        "legacy-note",
        "commander",
        json!({"operation":"comment","thread":task,"body":"A note that does not reopen the accepted work."}),
    );
    closed_as(&w, &accepted, "legacy");
    extend(&w, &main, &accepted, "legacy-follow", true);
    open_without_outcome(&w, &accepted);
    conclude(&w, "stop-legacy", &accepted, "stopped");
}

#[test]
fn each_recorded_outcome_is_sampled_once_whatever_its_recorded_time() {
    let mut w = Workspace::new();
    let main = start(&w);
    let achieved = accepted_goal(&w, "achieved-first").0;
    let awaiting = cancelled_goal(&w, "awaiting");
    let unjudged = accepted_goal(&w, "unjudged").0;
    let empty = empty_goal(&w, &main, "empty");
    conclude(&w, "achieve", &achieved, "achieved");
    super::goal_unconcluded::registered(&w);
    let check = |sample: &Value, closed: &str, gone: Option<&str>| {
        let goals = &sample["goals"];
        assert_eq!(goals[closed]["closed"], true, "{sample}");
        assert_eq!(goals[closed]["outcome"], "achieved", "{sample}");
        for open in [&awaiting, &unjudged, &empty] {
            assert_eq!(goals[open]["closed"], false, "{sample}");
        }
        assert!(gone.is_none_or(|id| goals.get(id).is_none()), "{sample}");
    };
    check(&sample(&mut w, 1), &achieved, None);
    let between = accepted_goal(&w, "between").0;
    conclude(&w, "between-outcome", &between, "achieved");
    Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .execute(
            "UPDATE mission_outcomes SET recorded_at='2000-01-01T00:00:00.000Z' WHERE mission=?1",
            [&between],
        )
        .unwrap();
    check(&sample(&mut w, 2), &between, Some(&achieved));
    let third = sample(&mut w, 3);
    assert!(third["goals"].get(&between).is_none(), "{third}");
    assert_eq!(third["goals"][&empty]["closed"], false, "{third}");
}
