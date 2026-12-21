use super::*;

#[test]
fn google_weekly_sample_uses_one_7d_window_and_skips_duplicate_labels() -> Result<()> {
    let now = 1_797_813_708_172;
    let reset = now / 1000 + 3600;
    let id = "google:8172a023f8733c1c6377";
    let dir = tempfile::tempdir()?;
    sample(
        dir.path(),
        &json!({"accounts":[{"provider":"google","gemini":true,"id":id,"updated_at":now,"windows":[
            {"label":"7d","remaining":70,"resets_at":reset},
            {"label":"5h","remaining":50,"resets_at":now / 1000 + 600}
        ]}]}),
        now,
    )?;
    let rows = weekly(&database(dir.path())?, now - 1000, now)?;
    assert_eq!(
        rows,
        [json!({
            "provider":"google", "number":1, "at":now, "start":now,
            "reset":reset * 1000, "used":30.0, "delta":null, "stale":false
        })]
    );
    let duplicate = tempfile::tempdir()?;
    sample(
        duplicate.path(),
        &json!({"accounts":[{"provider":"google","gemini":true,"id":id,"updated_at":now,"windows":[
            {"label":"5h","remaining":20,"resets_at":reset},
            {"label":"7d","remaining":70,"resets_at":reset},
            {"label":"7d","remaining":20,"resets_at":reset}
        ]}]}),
        now,
    )?;
    assert!(weekly(&database(duplicate.path())?, now - 1000, now)?.is_empty());
    Ok(())
}
