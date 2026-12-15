//! How `decision_for` reads install decisions out of the landing decision view. The rules themselves are
//! proved in Landing.lean; these cases cover only the JSON each rule input comes from.
use super::*;

const OLDER: &str = "6666666666666666666666666666666666666666";

fn install() -> String {
    format!("Install {HEAD}")
}

/// Append one main decision after `approve`'s commander answer (sequence 1).
pub(super) fn main_approves(view: &mut Value, report: &str) {
    view["questions"].as_array_mut().unwrap().push(json!({
        "id":"mq","thread":"task","actor":"main","respondent":"main","state":"answered",
        "basis":{"task":{"report":report}},"options":[install(),"Hold"],"answer":"mq-answer",
        "grounds":"Routine: the change stays inside the reported scope.","current":false}));
    let comments = view["comments"].as_array_mut().unwrap();
    comments.push(
        json!({"id":"mq","thread":"task","actor":"main","sequence":2,
        "main_at_write":true,"body":"Install this change?"}),
    );
    comments.push(
        json!({"id":"mq-answer","thread":"task","actor":"main","sequence":3,
        "main_at_write":true,"body":install()}),
    );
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

#[test]
fn main_record_is_read_from_its_own_written_as_main_comments() {
    let mut base = workspace();
    main_approves(&mut base, "report");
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
    main_approves(&mut other, "earlier");
    assert!(!clear(&other), "a decision on another report");
}

#[test]
fn commander_precedence_and_the_older_report_cases() {
    let mut view = workspace();
    approve(&mut view);
    main_approves(&mut view, "report");
    for refusal in ["Hold", "No"] {
        view["comments"][0]["body"] = json!(refusal);
        assert!(!clear(&view), "{refusal}");
    }

    // Approval overrides an eligible main Hold and also wins when it comes later.
    view["comments"][0]["body"] = json!(install());
    comment(&mut view, "mq-answer")["body"] = json!("Hold");
    assert!(clear(&view));
    view["comments"][0]["sequence"] = json!(99);
    view["questions"].as_array_mut().unwrap().reverse();
    assert!(clear(&view));

    // Only the older answer changes between approval and Hold.
    let mut earlier = workspace();
    approve(&mut earlier);
    let older = format!("Install {OLDER}");
    earlier["questions"][0]["basis"]["task"]["report"] = json!("earlier");
    earlier["questions"][0]["options"][0] = json!(older);
    for (answer, allowed) in [(older.as_str(), true), ("Hold", false)] {
        let mut view = earlier.clone();
        view["comments"][0]["body"] = json!(answer);
        assert!(!clear(&view));
        assert_eq!(decision(&view, false), allowed, "routine with {answer}");
        main_approves(&mut view, "report");
        assert_eq!(clear(&view), allowed, "main with {answer}");
    }
}

#[test]
fn unanswered_commander_question_needs_a_withdrawal() {
    let mut stale = workspace();
    approve(&mut stale);
    stale["comments"].as_array_mut().unwrap().remove(0);
    stale["questions"][0]["answer"] = Value::Null;
    stale["questions"][0]["state"] = json!("stale");
    stale["questions"][0]["basis"]["task"]["report"] = json!("earlier");
    assert!(!decision(&stale, false));
    let mut unanswered = stale.clone();
    main_approves(&mut unanswered, "report");
    assert!(!clear(&unanswered));

    // A commander question main withdrew holds main's choice on this report only.
    for (report, decides) in [("report", false), ("earlier", true)] {
        let mut view = stale.clone();
        view["questions"][0]["basis"]["task"]["report"] = json!(report);
        view["questions"][0]["state"] = json!("withdrawn");
        view["questions"][0]["withdrawal"] = json!({"actor":"main"});
        assert_eq!(decision(&view, false), decides, "routine with {report}");
        main_approves(&mut view, "report");
        assert_eq!(clear(&view), decides, "{report}");
        view["questions"][0]["withdrawal"]["actor"] = json!("commander");
        assert!(clear(&view), "withdrawn by the commander on {report}");
    }
}

#[test]
fn only_the_same_install_decision_carries_a_replaced_question() {
    // Both questions offer an older head on an earlier report, so no commander choice decides
    // this head and main's approval clears only while the replacement carries the open original.
    let mut view = workspace();
    approve(&mut view);
    let older = format!("Install {OLDER}");
    view["questions"][0]["basis"]["task"]["report"] = json!("earlier");
    view["questions"][0]["options"][0] = json!(older);
    view["comments"][0]["body"] = json!(older);
    let mut original = view["questions"][0].clone();
    original["id"] = json!("original");
    original["answer"] = Value::Null;
    original["state"] = json!("superseded");
    original["superseded_by"] = json!("cq");
    view["questions"]
        .as_array_mut()
        .unwrap()
        .insert(0, original);
    main_approves(&mut view, "report");
    assert!(clear(&view));

    let breaks: [Break; 4] = [
        ("another topic", |v| {
            v["questions"][1]["options"] = json!(["Monday", "Tuesday"]);
            v["comments"][0]["body"] = json!("Monday");
        }),
        ("another head", |v| {
            v["questions"][1]["options"][0] = json!(install());
            v["comments"][0]["body"] = json!(install());
        }),
        ("another report", |v| {
            v["questions"][1]["basis"]["task"]["report"] = json!("other")
        }),
        ("not for the commander", |v| {
            v["questions"][1]["respondent"] = json!("main")
        }),
    ];
    for (name, change) in breaks {
        let mut broken = view.clone();
        change(&mut broken);
        assert!(!clear(&broken), "{name}");
    }
}
