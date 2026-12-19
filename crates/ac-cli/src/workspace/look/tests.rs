use super::{finish_capture, rules, scan_listening};

#[test]
fn automatic_capture_rejects_a_failed_fixed_rule_and_keeps_the_rule_evidence() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("measurements.json");
    let reading = |screen: &str, size: &str, overflow: i64| {
        json!({"screen":screen,"size":size,"file":format!("{screen}-{size}.png"),"overflow":overflow,
            "chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]})
    };
    let mut readings = Vec::new();
    for screen in rules::SCREEN_PAGES {
        for (size, _, _) in rules::SCREEN_SIZES {
            readings.push(reading(
                screen,
                size,
                if screen == "level0" && size == "390x844-touch" {
                    3
                } else {
                    0
                },
            ));
        }
    }
    std::fs::write(&input, json!(readings).to_string()).unwrap();
    let error = finish_capture("http://127.0.0.1:1", dir.path(), &input, true, true)
        .unwrap_err()
        .to_string();
    assert!(error.contains("no-horizontal-overflow"), "{error}");
    assert!(dir.path().join("rules.json").is_file());
    let failed = finish_capture("http://127.0.0.1:1", dir.path(), &input, true, false).unwrap();
    assert_eq!(failed.len(), 1);
    assert!(failed[0].contains("no-horizontal-overflow"));
}

#[test]
fn readiness_discards_overlong_and_high_rate_prior_output() {
    let mut input = vec![b'x'; 1_048_576];
    input.push(b'\n');
    input.extend("noise\n".repeat(100_000).bytes());
    input.extend(b"Workspace listening on 127.0.0.1:1\n");
    input.extend(vec![b'z'; 1_048_576]);
    let mut ready = false;
    assert!(scan_listening(std::io::Cursor::new(input), || ready = true));
    assert!(ready);
}
