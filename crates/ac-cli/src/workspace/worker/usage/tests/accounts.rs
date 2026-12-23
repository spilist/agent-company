use super::*;

#[test]
fn account_samples_survive_reopening_and_never_span_a_reset() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let now = machines::now();
    let reset = now / 1000 + 3600;
    let collect = |at: u64, remaining: u64, end: u64| {
        sample(
            root,
            &json!({"accounts":[
                {"provider":"codex","id":"private-one","updated_at":at,"windows":[{"label":"7d","remaining":remaining,"resets_at":end}]},
                {"provider":"codex","id":"private-two","updated_at":at,"windows":[{"label":"7d","remaining":90,"resets_at":null}]},
                {"provider":"codex","id":"private-twice","updated_at":at,"windows":[{"label":"7d","remaining":70,"resets_at":end},{"label":"weekly","remaining":20,"resets_at":end}]},
                {"provider":"google","gemini":true,"id":"private-google","updated_at":at,"windows":[{"label":"5h","remaining":50,"resets_at":end},{"label":"7d","remaining":70,"resets_at":end}]},
                {"provider":"claude","id":"private-error","updated_at":at,"error":"failed","windows":[{"label":"7d","remaining":0,"resets_at":end}]}
            ]}),
            now,
        )
    };
    collect(now - 4000, 52, reset)?;
    collect(now - 2000, 50, reset)?;
    collect(now - 2000, 5, reset)?;
    collect(now - 3000, 1, reset + 1)?;
    let rows = weekly(&database(root)?, now - 5000, now)?;
    assert_eq!(rows.len(), 3);
    // The whole row, so an identifier in any field fails; its digits can also occur in a time.
    let google = rows.iter().find(|r| r["provider"] == "google").unwrap();
    assert_eq!(
        *google,
        json!({
            "provider":"google", "number":3, "at":now - 2000, "start":now - 4000,
            "reset":reset * 1000, "used":30.0, "delta":0.0, "stale":false
        })
    );
    let second = rows.iter().find(|r| r["used"] == 10.0).unwrap();
    let panel = machines::limits::panel(
        root,
        &json!({"accounts":[
            {"provider":"claude","id":"other"},
            {"provider":"codex","id":"private-two"}
        ]}),
    );
    assert_eq!(panel["accounts"][1]["number"], second["number"]);
    assert!(panel["accounts"][0]["number"].is_null());
    assert!(!json!(rows).to_string().contains("private"));
    assert!(rows.iter().any(|r| r["used"] == 50.0 && r["delta"] == 2.0));
    assert!(
        rows.iter()
            .any(|r| r["used"] == 10.0 && r["delta"].is_null())
    );
    collect(now, 99, reset + 604800)?;
    assert!(
        weekly(&database(root)?, now - 5000, now)?
            .iter()
            .all(|r| r["delta"].is_null())
    );
    Ok(())
}
