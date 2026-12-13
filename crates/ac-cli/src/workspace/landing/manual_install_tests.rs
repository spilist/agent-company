//! How `decision_for` reads install decisions out of `workspace show`. The rules themselves are
//! proved in Landing.lean; these cases cover only the JSON each rule input comes from.
use super::*;

const OLDER: &str = "6666666666666666666666666666666666666666";

fn install() -> String {
    format!("Install {HEAD}")
}

/// Main's own question `id` on `report`, answered with `body`, both written as main.
fn decide(view: &mut Value, id: &str, report: &str, body: &str) {
    let answer = format!("{id}-answer");
    let n = view["comments"].as_array().unwrap().len() as i64;
    view["questions"].as_array_mut().unwrap().push(json!({
        "id":id,"thread":"task","actor":"main","respondent":"main","state":"answered",
        "basis":{"task":{"report":report}},"options":[install(),"Hold"],"answer":answer,
        "grounds":"Routine: the change stays inside the reported scope.","current":false}));
    let comments = view["comments"].as_array_mut().unwrap();
    comments.push(json!({"id":id,"thread":"task","actor":"main","sequence":n * 2 + 10,"main_at_write":true,"body":"Install this change?"}));
    comments.push(json!({"id":answer,"thread":"task","actor":"main","sequence":n * 2 + 11,"main_at_write":true,"body":body}));
}

/// A commander question on `report` offering `option`, answered with `body` or left open.
fn ask_commander(view: &mut Value, id: &str, report: &str, option: &str, body: Option<&str>) {
    let n = view["comments"].as_array().unwrap().len() as i64;
    let answer = body.map(|_| format!("{id}-answer"));
    view["questions"].as_array_mut().unwrap().push(json!({
        "id":id,"thread":"task","actor":"main","respondent":"commander",
        "state":if body.is_some() { "answered" } else { "waiting" },
        "basis":{"task":{"report":report}},"options":[option,"Hold"],"answer":answer,"current":body.is_none()}));
    if let (Some(answer), Some(body)) = (answer, body) {
        view["comments"].as_array_mut().unwrap().push(
            json!({"id":answer,"thread":"task","actor":"commander","sequence":n * 2 + 10,"body":body}));
    }
}

fn comment<'a>(view: &'a mut Value, id: &str) -> &'a mut Value {
    view["comments"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|c| c["id"] == id)
        .unwrap()
}

type Break = (&'static str, fn(&mut Value));

fn clear(view: &Value) -> bool {
    decision_for(
        view,
        "task",
        report(view, "task").unwrap(),
        &Value::Null,
        true,
        HEAD,
    )
    .unwrap()
}

fn routine(view: &Value) -> bool {
    decision_for(
        view,
        "task",
        report(view, "task").unwrap(),
        &Value::Null,
        false,
        HEAD,
    )
    .unwrap()
}

#[test]
fn main_record_is_read_from_its_own_written_as_main_comments() {
    let mut base = workspace();
    decide(&mut base, "mq", "report", &install());
    assert!(clear(&base));
    let breaks: [Break; 7] = [
        ("answer not written as main", |v| {
            comment(v, "mq-answer")["main_at_write"] = Value::Null
        }),
        ("question not written as main", |v| {
            comment(v, "mq")["main_at_write"] = Value::Null
        }),
        ("no grounds", |v| v["questions"][0]["grounds"] = json!(" ")),
        ("asked of main by someone else", |v| {
            v["questions"][0]["actor"] = json!("worker")
        }),
        ("answered by another session", |v| {
            comment(v, "mq-answer")["actor"] = json!("worker")
        }),
        ("hold", |v| comment(v, "mq-answer")["body"] = json!("Hold")),
        ("commander message after the question", |v| {
            v["comments"].as_array_mut().unwrap().push(
                json!({"id":"note","thread":"task","actor":"commander","sequence":99,"body":"Later"}));
        }),
    ];
    for (name, change) in breaks {
        let mut view = base.clone();
        change(&mut view);
        assert!(!clear(&view), "{name}");
    }
    let mut other = workspace();
    decide(&mut other, "mq", "earlier", &install());
    assert!(!clear(&other), "a decision on another report");
}

#[test]
fn commander_precedence_and_the_older_report_cases() {
    // The commander's choice on this report wins either way.
    let mut view = workspace();
    ask_commander(&mut view, "cq", "report", &install(), Some("Hold"));
    decide(&mut view, "mq", "report", &install());
    assert!(!clear(&view));
    let mut view = workspace();
    decide(&mut view, "mq", "report", "Hold");
    ask_commander(&mut view, "cq", "report", &install(), Some(&install()));
    assert!(clear(&view));

    // An earlier approval neither covers the new head nor stops main from deciding it.
    let mut view = workspace();
    let older = format!("Install {OLDER}");
    ask_commander(&mut view, "cq", "earlier", &older, Some(&older));
    assert!(!clear(&view));
    decide(&mut view, "mq", "report", &install());
    assert!(clear(&view));

    // An earlier hold stays in force for main's choice and for routine landings alike.
    let mut view = workspace();
    ask_commander(&mut view, "cq", "earlier", &older, Some("Hold"));
    assert!(!routine(&view));
    decide(&mut view, "mq", "report", &install());
    assert!(!clear(&view));

    // A commander question main withdrew holds main's choice on this report only.
    for (report, decides) in [("report", false), ("earlier", true)] {
        let mut view = workspace();
        ask_commander(&mut view, "cq", report, &install(), None);
        view["questions"][0]["current"] = json!(false);
        view["questions"][0]["state"] = json!("withdrawn");
        view["questions"][0]["withdrawal"] = json!({"actor":"main"});
        assert_eq!(routine(&view), decides, "routine with {report}");
        decide(&mut view, "mq", "report", &install());
        assert_eq!(clear(&view), decides, "{report}");
        view["questions"][0]["withdrawal"]["actor"] = json!("commander");
        assert!(clear(&view), "withdrawn by the commander on {report}");
    }
    // Staleness alone does not release an older report's unanswered commander question.
    let mut view = workspace();
    ask_commander(&mut view, "cq", "earlier", &install(), None);
    view["questions"][0]["current"] = json!(false);
    view["questions"][0]["state"] = json!("stale");
    decide(&mut view, "mq", "report", &install());
    assert!(!clear(&view));

    // A replacement carries a commander install question only with the same report and option.
    let older = format!("Install {OLDER}");
    for (options, answer, carried) in [
        (json!(["Monday", "Tuesday"]), "Monday".to_string(), false),
        (json!([older.clone(), "Hold"]), older.clone(), false),
        (json!([install(), "Hold"]), install(), true),
    ] {
        let mut view = workspace();
        ask_commander(&mut view, "cq", "report", &install(), None);
        ask_commander(&mut view, "next", "report", "Monday", Some(&answer));
        view["questions"][1]["options"] = options;
        view["questions"][0]["current"] = json!(false);
        view["questions"][0]["state"] = json!("superseded");
        view["questions"][0]["superseded_by"] = json!("next");
        decide(&mut view, "mq", "report", &install());
        assert_eq!(clear(&view), carried, "{answer}");
    }
}
