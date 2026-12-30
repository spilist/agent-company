use super::*;

#[test]
fn an_external_followup_names_a_changed_list_only_once() {
    let checks = Checks {
        every_seconds: 60,
        valid_seconds: 600,
        unknown_seconds: None,
        settle_seconds: None,
        checks: vec![Check {
            subject: "External contributions".into(),
            command: ["ac", "worker", "external-pulls", "--check"]
                .map(String::from)
                .into(),
            owner: None,
            notify_main_if_unowned: true,
        }],
    };
    let places = json!({"main_conversation":"main-operations","sessions":[],"conversations":{}});
    let old = "1 external contributions · #1 · fixture-user · First · old";
    let read = |summary| {
        vec![json!({"subject":"External contributions","level":"attention","summary":summary})]
    };
    let mut occurrence = json!({"id":1,"key":"duty-occurrence-1-fixture","subject":"External contributions","cause":"attention","began_at":"2026-01-01T00:00:00Z","told":true,"first_body":format!("Output of the check, quoted as data: {}",Value::from(old)),"followups":[]});
    assert!(post(&checks, "fixture", &places, &occurrence, &read(old)).is_none());
    let new = "2 external contributions · #1 and #2 · new";
    let followup = post(&checks, "fixture", &places, &occurrence, &read(new)).unwrap();
    assert!(
        followup["key"]
            .as_str()
            .unwrap()
            .starts_with("watch-followup-1-")
    );
    occurrence["followups"] = json!([followup["key"]]);
    assert!(post(&checks, "fixture", &places, &occurrence, &read(new)).is_none());
    let outage = vec![
        json!({"subject":"External contributions","level":"unknown","summary":"The check could not tell."}),
    ];
    let notice = post(&checks, "fixture", &places, &occurrence, &outage).unwrap();
    occurrence["followups"]
        .as_array_mut()
        .unwrap()
        .push(notice["key"].clone());
    assert!(post(&checks, "fixture", &places, &occurrence, &outage).is_none());
    assert!(post(&checks, "fixture", &places, &occurrence, &read(old)).is_none());
}

#[test]
fn integration_monitor_adds_one_companion_only_when_capacity_allows() {
    let make = |valid_seconds| Checks {
        every_seconds: 120,
        valid_seconds,
        unknown_seconds: None,
        settle_seconds: None,
        checks: vec![Check {
            subject: "Integration PR lifecycle".into(),
            command: vec!["fixture".into()],
            owner: None,
            notify_main_if_unowned: true,
        }],
    };
    let mut checks = make(600);
    assert_eq!(companion::include(&mut checks, "/fixture/ac"), None);
    assert_eq!(companion::include(&mut checks, "/fixture/ac"), None);
    assert_eq!(checks.checks.len(), 2);
    assert_eq!(
        checks.checks[1].command[1..],
        ["worker", "external-pulls", "--check"]
    );
    let mut tight = make(260);
    assert!(companion::include(&mut tight, "/fixture/ac").is_some());
    assert_eq!(tight.checks.len(), 1);
    let mut conflict = make(600);
    conflict.checks.push(Check {
        subject: "External contributions".into(),
        command: vec!["unrelated".into()],
        owner: None,
        notify_main_if_unowned: true,
    });
    assert!(companion::include(&mut conflict, "/fixture/ac").is_some());
    assert_eq!(conflict.checks.len(), 2);
}
