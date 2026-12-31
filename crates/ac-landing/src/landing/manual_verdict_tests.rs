use super::*;

#[test]
fn a_posted_verdict_stands_in_only_for_a_silent_main_on_a_routine_report() {
    let (tmp, gh) = site();
    let (dir, gh) = (tmp.path(), github(&gh));
    let work = queued();
    let candidate = candidate(&work, false);
    let mut silent = workspace();
    let report = &mut silent["journal"]["tasks"][0]["reports"][0];
    report["commit"] = json!(TRIAL);
    report["evidence"] = json!([{"reference":"ac:queue","observation":"routine"}]);
    silent["comments"] = json!([]);
    silent["main_decisions"] = json!([]);
    silent["main_quiet_ms"] = json!(1_200_000);
    let at = "2026-12-11T00:01:00Z";
    let posted = json!({"id":12,"user":{"login":"spilist"},"created_at":at,"updated_at":at,
        "performed_via_github_app":{"id":1_144_995}});
    let run = |body: String, field: &str, value: Value| {
        let mut view = silent.clone();
        let mut comments = vec![posted.clone()];
        comments[0]["body"] = Value::String(body);
        for channel in ["reviews", "inline"] {
            store(dir, channel, json!([]));
        }
        match field {
            "reply" => comments.push(value),
            "reviews" | "inline" => store(dir, field, value),
            "evidence" => view["journal"]["tasks"][0]["reports"][0][field] = value,
            _ if posted.get(field).is_some() => comments[0][field] = value,
            _ => view[field] = value,
        }
        store(dir, "comments", json!(comments));
        let source = Source::Queue(&candidate);
        submit(&gh, &dir.join("hold"), "task", 7, false, source, || {
            Ok(view.clone())
        })
    };
    let standard = |verdict: &str| ready_review(&format!("No blockers.\n{verdict}"));
    let findings = [
        "Base: tests pass.\nHead: the lock fails.\nVerdict: changes",
        "Reproduce with this sample:\n```text\nBase: `abc`\n```\nVerdict: changes",
    ];
    for finding in findings {
        let prose = finding.strip_suffix("\nVerdict: changes").unwrap();
        let reordered = format!("Reviewed head: {HEAD}\nVerdict: changes\nBase: {BASE}\n\n{prose}");
        for body in [ready_review(finding), reordered] {
            assert!(
                run(body, "questions", json!([]))
                    .unwrap_err()
                    .is::<Blocker>()
            );
        }
    }
    let comparison = |verdict: &str| {
        format!(
            "Reviewed head: {HEAD}\n{verdict}\nBase: {BASE}\n\nBase: tests pass.\nHead: the lock fails."
        )
    };
    assert_eq!(
        run(comparison("Verdict: merge"), "questions", json!([])).unwrap()["ready"],
        true
    );
    assert!(
        run(comparison("Verdict: changes"), "questions", json!([]))
            .unwrap_err()
            .is::<Blocker>()
    );
    let conflict =
        format!("Reviewed head: {HEAD}\nVerdict: merge\nBase: {BASE}\n\nVerdict : changes");
    let invalid = run(conflict, "questions", json!([])).unwrap_err();
    assert!(review_pending(invalid.as_ref()));
    for early in ["", "Verdict: merge\n"] {
        for duplicate in [
            format!("Base: {BASE}"),
            format!("Base: {TRIAL}"),
            format!("Head: {HEAD}"),
        ] {
            let tail = if early.is_empty() {
                "\nVerdict: merge"
            } else {
                ""
            };
            let body = format!(
                "Reviewed head: {HEAD}\n{early}Base: {BASE}\n{duplicate}\n\nIndependent findings.{tail}"
            );
            let result = run(body, "questions", json!([]));
            assert!(result.is_err(), "ambiguous header was accepted");
        }
    }
    let separated = format!(
        "Reviewed head: {HEAD}\nBase: {BASE}\nVerdict: merge\nBase: {TRIAL}\n\nIndependent findings."
    );
    assert!(run(separated, "questions", json!([])).is_err());
    for verdict in [
        "",
        "Verdict: merge\nVerdict: changes",
        "Verdict: merge\nVerdict : changes",
        "Verdict: changes\nverdict: merge",
        "Verdict: block",
    ] {
        let waits = run(standard(verdict), "questions", json!([])).unwrap();
        assert_eq!(waits["review_wait"], true, "{verdict}: {waits}");
    }
    for verdict_first in [false, true] {
        let review = |verdict: &str| {
            if verdict_first {
                format!("Reviewed head: {HEAD}\n{verdict}\nBase: {BASE}\n\nIndependent findings.")
            } else {
                standard(verdict)
            }
        };
        let merge = || review("Verdict: merge");
        assert_eq!(run(merge(), "questions", json!([])).unwrap()["ready"], true);
        let changes = run(review("Verdict: changes"), "questions", json!([])).unwrap_err();
        assert!(changes.is::<Blocker>() && changes.to_string().contains("Verdict: changes"));
        let after_reply = run(
            review("Verdict: changes"),
            "reply",
            json!({"id":13,"user":{"login":"worker"},"body":"New evidence."}),
        )
        .unwrap();
        assert_eq!(after_reply["review_wait"], true);
        let question = json!([{"id":"q","thread":"task","actor":"commander","respondent":"commander",
            "state":"open","current":true,"options":[],"answer":null}]);
        for (field, value) in [
            ("performed_via_github_app", Value::Null),
            ("updated_at", json!("2026-12-11T00:02:00Z")),
            (
                "reply",
                json!({"id":13,"user":{"login":"worker"},"body":"New evidence."}),
            ),
            ("reviews", json!([{"id":77}])),
            ("inline", json!([{"id":77}])),
            ("main_quiet_ms", json!(1_199_999)),
            ("main_decisions", json!([["task", "report"]])),
            (
                "evidence",
                json!([{"reference":"ac:queue","observation":"decision"}]),
            ),
            ("questions", question),
        ] {
            let waits = run(merge(), field, value).unwrap();
            assert_eq!(
                waits["review_wait"], true,
                "{verdict_first} {field}: {waits}"
            );
        }
    }
}
