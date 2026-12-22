use super::{SCREEN_PAGES, SCREEN_SIZES, report, retained_report_valid};
use serde_json::json;
use std::fs;

#[test]
fn each_rule_fails_on_its_own_reading_and_a_clean_screen_passes() {
    use serde_json::Value;
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("measurements.json");
    let control = |size: f64| json!([{"size":size,"width":size,"height":size,"minWidth":"0px","minHeight":"0px","display":"block","name":"x"}]);
    // A clean phone goal board; each case below changes exactly one field.
    let clean = json!({"screen":"goal-board","size":"390x844-touch","file":"f.png","overflow":0,
        "chrome":"74 reported · 18/74\nproof 3 met","squares":["■","□"],"duplicateThread":false,
        "boardCounts":[{"count":2,"drawn":2}],"smallestControls":control(44.),"shortcuts":[]});
    let clean_with_file = || {
        let mut reading = clean.clone();
        reading["file"] = json!("goal-board-390x844-touch.png");
        reading
    };
    let desktop = json!({"screen":"goal-board","size":"1280x800","file":"goal-board-1280x800.png","overflow":0,
        "chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]});
    let readings = |phone: &Value, desktop: &Value| {
        SCREEN_PAGES
            .iter()
            .flat_map(|screen| {
                SCREEN_SIZES.iter().map(move |(size, _, _)| {
                    if *screen == "goal-board" {
                        if *size == "390x844-touch" {
                            phone.clone()
                        } else {
                            desktop.clone()
                        }
                    } else {
                        json!({"screen":screen,"size":size,"file":format!("{screen}-{size}.png"),"overflow":0,
                            "chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]})
                    }
                })
            })
            .collect::<Vec<_>>()
    };
    let run = |field: &str, value: Value| {
        let mut reading = clean.clone();
        if !field.is_empty() {
            reading[field] = value;
        }
        reading["file"] = json!("goal-board-390x844-touch.png");
        fs::write(&input, json!(readings(&reading, &desktop)).to_string()).unwrap();
        let failed = report("http://o", dir.path(), &input, true).unwrap();
        failed
            .iter()
            .map(|f| {
                f.split(": ")
                    .nth(1)
                    .unwrap()
                    .split(' ')
                    .next()
                    .unwrap()
                    .to_owned()
            })
            .collect::<Vec<_>>()
    };
    assert!(run("", json!(null)).is_empty());
    assert!(
        run(
            "shortcuts",
            json!([{"to":"anywhere","arrives":true,"destinationOnScreen":false}])
        )
        .is_empty()
    );
    // The touch rule binds the phone only: a small desktop control fails nothing.
    let mut small_desktop = desktop.clone();
    small_desktop["smallestControls"] = control(10.);
    fs::write(
        &input,
        json!(readings(&clean_with_file(), &small_desktop)).to_string(),
    )
    .unwrap();
    assert!(
        report("http://o", dir.path(), &input, true)
            .unwrap()
            .is_empty()
    );
    for (field, value, rule) in [
        ("overflow", json!(3), "no-horizontal-overflow"),
        (
            "shortcuts",
            json!([{"to":"anywhere","arrives":true,"destinationOnScreen":true}]),
            "no-redundant-shortcut",
        ),
        (
            "shortcuts",
            json!([{"to":"anywhere","arrives":false,"destinationOnScreen":false}]),
            "no-redundant-shortcut",
        ),
        ("chrome", json!("◆"), "squares-only"),
        ("squares", json!(["◇"]), "squares-only"),
        (
            "chrome",
            json!("3 reported · 18/74"),
            "no-unsourced-numbers",
        ),
        ("chrome", json!("2 more conditions"), "no-unsourced-numbers"),
        ("duplicateThread", json!(true), "no-duplicate-conversation"),
        (
            "boardCounts",
            json!([{"count":3,"drawn":2}]),
            "board-counts-match",
        ),
        ("chrome", json!("Open board to write"), "no-boilerplate"),
        ("smallestControls", control(30.), "touch-targets-44px"),
        // ASCII word boundaries, as in the browser rule, on either side of Hangul.
        ("chrome", json!("목표of 3 met"), "condition-lines-only"),
        ("chrome", json!("of 3 met입니다"), "condition-lines-only"),
    ] {
        assert_eq!(run(field, value.clone()), [rule], "{field} {value}");
    }
    let written: Value =
        serde_json::from_slice(&fs::read(dir.path().join("rules.json")).unwrap()).unwrap();
    assert_eq!(written["screens"].as_array().unwrap().len(), 12);
    let md = fs::read_to_string(dir.path().join("rules.md")).unwrap();
    assert!(md.contains("- FAIL condition-lines-only"));
    let screens = written["screens"].as_array().unwrap();
    assert!(retained_report_valid(screens, &md));
    let mut missing = screens.clone();
    missing[0]["rules"].as_array_mut().unwrap().pop();
    assert!(!retained_report_valid(&missing, &md));
    assert!(!retained_report_valid(screens, "# Look rules"));
    fs::write(&input, "[]").unwrap();
    assert!(report("http://o", dir.path(), &input, true).is_err());
    let mut complete = readings(&clean_with_file(), &desktop);
    complete.pop();
    fs::write(&input, json!(complete).to_string()).unwrap();
    assert!(report("http://o", dir.path(), &input, true).is_err());
    let mut duplicate = readings(&clean_with_file(), &desktop);
    duplicate[1] = duplicate[0].clone();
    fs::write(&input, json!(duplicate).to_string()).unwrap();
    assert!(report("http://o", dir.path(), &input, true).is_err());
    let mut mismatched = readings(&clean_with_file(), &desktop);
    mismatched[0]["file"] = json!("links-1280x800.png");
    fs::write(&input, json!(mismatched).to_string()).unwrap();
    assert!(report("http://o", dir.path(), &input, true).is_err());
}

#[test]
fn ordinary_capture_accepts_a_sparse_available_screen_set() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("measurements.json");
    let reading = |screen: &str, size: &str| {
        json!({"screen":screen,"size":size,"file":format!("{screen}-{size}.png"),"overflow":0,
            "chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]})
    };
    let sparse = json!([
        reading("level0", "390x844-touch"),
        reading("level0", "1280x800"),
        reading("links", "390x844-touch"),
        reading("links", "1280x800")
    ]);
    fs::write(&input, sparse.to_string()).unwrap();
    let photo = |name: &str, width: u32, height: u32| {
        let file = fs::File::create(dir.path().join(name)).unwrap();
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![255; width as usize * height as usize * 3])
            .unwrap();
    };
    photo("level0-390x844-touch.png", 390, 844);
    photo("level0-1280x800.png", 1280, 800);
    photo("links-390x844-touch.png", 390, 844);
    photo("links-1280x800.png", 1280, 800);
    assert!(report("http://o", dir.path(), &input, false).is_ok());
    fs::remove_file(dir.path().join("level0-1280x800.png")).unwrap();
    assert!(
        report("http://o", dir.path(), &input, false)
            .unwrap_err()
            .to_string()
            .contains("Missing captured photograph")
    );
    photo("level0-1280x800.png", 390, 844);
    assert!(
        report("http://o", dir.path(), &input, false)
            .unwrap_err()
            .to_string()
            .contains("not a complete 1280x800 PNG")
    );
    photo("level0-1280x800.png", 1280, 800);
    let path = dir.path().join("level0-1280x800.png");
    let complete = fs::read(&path).unwrap();
    let mut corrupted = complete.clone();
    let byte = corrupted.len() / 2;
    corrupted[byte] ^= 0xff;
    fs::write(&path, corrupted).unwrap();
    assert!(report("http://o", dir.path(), &input, false).is_err());
    fs::write(&path, &complete[..24]).unwrap();
    assert!(report("http://o", dir.path(), &input, false).is_err());
    assert!(report("http://o", dir.path(), &input, true).is_err());
}
