use super::*;
use crate::workspace::look::rules::{SCREEN_PAGES, SCREEN_SIZES};

fn github(executable: &Path) -> GitHub<'_> {
    GitHub {
        repository: REPO,
        executable,
    }
}

fn files(dir: &Path, names: &[&str]) {
    let mut pr: Value = serde_json::from_slice(&fs::read(dir.join("pr")).unwrap()).unwrap();
    pr["changed_files"] = json!(names.len());
    store(dir, "pr", pr);
    store(
        dir,
        "files",
        json!(
            names
                .iter()
                .map(|f| json!({"filename":f,"status":"modified"}))
                .collect::<Vec<_>>()
        ),
    );
}

fn run(dir: &Path, view: &Value) -> Result<Value> {
    attempt(
        &github(&dir.join("gh")),
        &dir.join("hold"),
        "task",
        7,
        false,
        || Ok(view.clone()),
    )
}

fn photos(dir: &Path, changed: bool) -> Value {
    screens::fixture(
        dir,
        &screens::Pair {
            base: BASE,
            head: HEAD,
            merge: TRIAL,
            tree: TREE,
        },
        changed,
    )
    .unwrap()
}

#[test]
fn web_docs_and_workspace_tests_land_but_moving_code_out_needs_photographs() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    let mut view = workspace();
    approve(&mut view);
    let rejected = |view: &Value, file: Value, reason: &str| {
        store(dir, "files", json!([file]));
        let err = run(dir, view).unwrap_err().to_string();
        assert!(err.contains(reason), "{err}");
        assert!(!dir.join("hold").exists() && !dir.join("sent").exists());
    };
    let rename =
        |new: &str, old: &str| json!({"filename":new,"previous_filename":old,"status":"renamed"});
    let needs = format!("ac worker screens {TRIAL}");
    for (new, old) in [
        ("docs/Guide.md", "web/page.svelte"),
        ("web/tests/page.ts", "web/src/page.ts"),
        ("web/src/page.ts", "web/tests/page.ts"),
        ("web/page.svelte", "web/Guide.md"),
    ] {
        rejected(&view, rename(new, old), &needs);
    }
    let routine = workspace();
    let viewport = "vendor/overlord/web/src/viewport.ts";
    rejected(
        &routine,
        json!({"filename":viewport,"status":"modified"}),
        &needs,
    );
    rejected(&routine, rename("docs/Guide.md", viewport), &needs);
    rejected(
        &routine,
        json!({"status":"renamed","filename":"docs/Guide.md","previous_filename":null}),
        "previous_filename",
    );
    files(
        dir,
        &[
            "web/Journal.md",
            "vendor/overlord/web/Guide.md",
            "web/tests/phone-layout.spec.ts",
            "web/tests/comment-fixture.ts",
        ],
    );
    let result = run(dir, &workspace()).unwrap();
    assert_eq!(result["merged"], MERGED);
    assert!(result["screens"].is_null());
}

#[test]
fn identical_release_reload_captures_land_once_and_bind_the_recovered_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    files(
        dir,
        &[
            "docs/design/reviews/Page Release.md",
            "web/src/reading.ts",
            "web/src/release.svelte.ts",
            "web/tests/comment-fixture.ts",
            "web/tests/phone-find.spec.ts",
        ],
    );
    let expected = photos(dir, false);
    let result = run(dir, &workspace()).unwrap();
    assert_eq!(result["merged"], MERGED);
    let saved: Value = serde_json::from_slice(&fs::read(dir.join("hold")).unwrap()).unwrap();
    assert_eq!(saved["screens"], expected);
    assert_eq!(result["screens"], expected);
    assert_eq!(expected["outcome"], "no visible change");
    assert_eq!(expected["photos"].as_array().unwrap().len(), 12);
    assert_eq!(confirmed(&github(&dir.join("gh")), &saved).unwrap(), MERGED);
    store(
        dir,
        "commit",
        json!({"sha":MERGED,"tree":{"sha":BASE},"parents":[{"sha":BASE},{"sha":HEAD}]}),
    );
    let error = check_merged(&github(&dir.join("gh")), &dir.join("hold"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("Merge tree differs"), "{error}");
}

#[test]
fn unavailable_capture_is_bound_recorded_and_does_not_block_a_routine_change() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    files(dir, &["web/src/reading.ts"]);
    let pair = screens::Pair {
        base: BASE,
        head: HEAD,
        merge: TRIAL,
        tree: TREE,
    };
    let evidence =
        screens::unavailable_for(dir, &pair, "Screen browser failed. Missing Playwright").unwrap();
    assert_eq!(evidence["outcome"], "capture unavailable");
    assert_eq!(
        evidence["reason"],
        "Screen browser failed. Missing Playwright"
    );
    let blocked = run(dir, &workspace()).unwrap_err().to_string();
    assert!(blocked.contains("decision clear=false"), "{blocked}");
    assert!(!dir.join("hold").exists() && !dir.join("sent").exists());
    let mut view = workspace();
    approve(&mut view);
    let result = run(dir, &view).unwrap();
    assert_eq!(result["merged"], MERGED);
    assert_eq!(result["screens"], evidence);
    let saved: Value = serde_json::from_slice(&fs::read(dir.join("hold")).unwrap()).unwrap();
    assert_eq!(saved["screens"], evidence);
}

#[test]
fn unavailable_capture_requires_its_reason_and_exact_integration() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    files(dir, &["web/src/reading.ts"]);
    let pair = screens::Pair {
        base: BASE,
        head: HEAD,
        merge: TRIAL,
        tree: TREE,
    };
    assert!(
        screens::unavailable_for(dir, &pair, "  ")
            .unwrap_err()
            .to_string()
            .contains("has no reason")
    );
    let evidence = screens::unavailable_for(dir, &pair, "browser unavailable").unwrap();
    let root = dir.join("ac-screens").join(TRIAL);
    let mut damaged = evidence.clone();
    damaged["reason"] = json!(" ");
    store(&root, "screens.json", damaged);
    assert!(
        run(dir, &workspace())
            .unwrap_err()
            .to_string()
            .contains("Incomplete or mixed")
    );
    let mut mixed = evidence.clone();
    mixed["images"] = json!([]);
    store(&root, "screens.json", mixed.clone());
    assert!(
        run(dir, &workspace())
            .unwrap_err()
            .to_string()
            .contains("Incomplete or mixed")
    );
    assert!(screens::requires_decision(&mixed));
    let mut stale = evidence;
    stale["tree"] = json!(MERGED);
    store(&root, "screens.json", stale);
    assert!(
        run(dir, &workspace())
            .unwrap_err()
            .to_string()
            .contains("no longer matches")
    );
    fs::remove_dir_all(&root).unwrap();
    photos(dir, false);
    let unavailable = json!({
        "base":BASE,
        "head":HEAD,
        "merge":TRIAL,
        "tree":TREE,
        "outcome":"capture unavailable",
        "reason":"browser unavailable",
    });
    store(&root, "screens.json", unavailable.clone());
    assert!(
        run(dir, &workspace())
            .unwrap_err()
            .to_string()
            .contains("have no matching obligation")
    );
    fs::remove_dir_all(root.join("before")).unwrap();
    assert!(
        run(dir, &workspace())
            .unwrap_err()
            .to_string()
            .contains("unrelated evidence: after")
    );
    fs::remove_dir_all(&root).unwrap();
    photos(dir, false);
    let mut retained = unavailable;
    retained["retained"] = json!("before");
    store(&root, "screens.json", retained);
    fs::remove_dir_all(root.join("after")).unwrap();
    assert!(run(dir, &workspace()).is_err());
    let screens = SCREEN_PAGES
        .iter()
        .flat_map(|page| {
            SCREEN_SIZES.iter().map(move |(size, _, _)| {
                json!({
                    "screen":page,
                    "size":size,
                    "file":format!("{page}-{size}.png"),
                    "rules":[{"rule":"arbitrary","pass":true,"actual":"x"}]
                })
            })
        })
        .collect::<Vec<_>>();
    fs::write(
        root.join("before/rules.json"),
        json!({"origin":"http://o","screens":screens}).to_string(),
    )
    .unwrap();
    fs::write(root.join("before/rules.md"), "# Look rules").unwrap();
    assert!(
        run(dir, &workspace())
            .unwrap_err()
            .to_string()
            .contains("does not match")
    );
}

#[test]
fn a_later_capture_failure_never_replaces_completed_pixels() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let pair = screens::Pair {
        base: BASE,
        head: HEAD,
        merge: TRIAL,
        tree: TREE,
    };
    let expected = photos(dir, true);
    let preserved = screens::unavailable_for(dir, &pair, "browser unavailable").unwrap();
    assert_eq!(preserved, expected);
}

#[test]
fn retained_photographs_are_bound_to_their_original_side() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    files(dir, &["web/src/reading.ts"]);
    let root = dir.join("ac-screens").join(TRIAL);
    let unavailable = json!({
        "base":BASE,
        "head":HEAD,
        "merge":TRIAL,
        "tree":TREE,
        "outcome":"capture unavailable",
        "reason":"browser unavailable",
        "retained":"before",
    });
    photos(dir, true);
    assert!(root.join("before/binding.json").is_file());
    store(&root, "screens.json", unavailable.clone());
    let original = fs::read(root.join("before/postit-390x844-touch.png")).unwrap();
    let changed = fs::read(root.join("after/postit-390x844-touch.png")).unwrap();
    assert_ne!(original, changed);
    fs::write(root.join("before/postit-390x844-touch.png"), changed).unwrap();
    fs::remove_dir_all(root.join("after")).unwrap();
    fs::remove_file(root.join("difference-postit.png")).unwrap();
    let binding: Value =
        serde_json::from_slice(&fs::read(root.join("before/binding.json")).unwrap()).unwrap();
    assert_ne!(
        binding["photos"]
            .as_array()
            .unwrap()
            .iter()
            .find(|photo| photo["file"] == "postit-390x844-touch.png")
            .unwrap()["digest"],
        crate::storage::digest(&fs::read(root.join("before/postit-390x844-touch.png")).unwrap())
    );
    let error = run(dir, &workspace()).unwrap_err().to_string();
    assert!(
        error.contains("no longer matches its integration and photographs"),
        "{error}"
    );

    fs::remove_dir_all(&root).unwrap();
    photos(dir, false);
    store(&root, "screens.json", unavailable);
    fs::remove_dir_all(root.join("after")).unwrap();
    let other = tempfile::tempdir().unwrap();
    let foreign = "f".repeat(40);
    screens::fixture(
        other.path(),
        &screens::Pair {
            base: &foreign,
            head: HEAD,
            merge: TRIAL,
            tree: TREE,
        },
        false,
    )
    .unwrap();
    let foreign_before = other.path().join("ac-screens").join(TRIAL).join("before");
    for entry in fs::read_dir(&foreign_before).unwrap().flatten() {
        fs::copy(entry.path(), root.join("before").join(entry.file_name())).unwrap();
    }
    let error = run(dir, &workspace()).unwrap_err().to_string();
    assert!(
        error.contains("no longer matches its integration and photographs"),
        "{error}"
    );
}

#[test]
fn one_pixel_requires_the_difference_on_the_latest_approval() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    files(dir, &["web/src/reading.ts"]);
    let evidence = photos(dir, true);
    let root = dir.join("ac-screens").join(TRIAL);
    let image = fs::read(root.join("difference-postit.png")).unwrap();
    let id = crate::storage::digest(&image);
    assert_eq!(evidence["images"][0]["id"], id);
    for size in ["1280x800", "390x844-touch"] {
        let photo = evidence["photos"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["file"] == format!("postit-{size}.png"))
            .unwrap();
        assert_eq!(photo["changed_pixels"], 1);
    }
    let mut reader = png::Decoder::new(std::io::Cursor::new(image))
        .read_info()
        .unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let sheet = reader.next_frame(&mut data).unwrap();
    assert_eq!((sheet.width, sheet.height), (1670, 2532));
    for (x, y) in [(0, 2 * 844), (390, 2 * 800)] {
        let start = (y * 1670 + x) * 3;
        assert_eq!(&data[start..start + 3], &[212, 0, 72]);
    }
    let mut view = workspace();
    approve(&mut view);
    view["questions"][0]["images"] = json!([id]);
    // latest_screen_answer assumes an exact attachment check. A different image must not count.
    let mut later = view["questions"][0].clone();
    later["id"] = json!("later");
    later["answer"] = json!("later-yes");
    later["images"] = json!([crate::storage::digest(b"another photograph")]);
    view["questions"].as_array_mut().unwrap().push(later);
    view["comments"].as_array_mut().unwrap().push(
        json!({"thread":"task","actor":"commander","id":"later-yes","sequence":2,"body":format!("Install {HEAD}")}),
    );
    let error = run(dir, &view).unwrap_err().to_string();
    assert!(error.contains("decision clear=false"), "{error}");
    assert!(!dir.join("hold").exists() && !dir.join("sent").exists());
    view["questions"][0]["images"] = Value::Null;
    view["questions"][1]["images"] = json!([id]);
    assert_eq!(
        run(dir, &view).unwrap()["screens"]["outcome"],
        "visible change"
    );
}

#[test]
fn routine_integration_needs_the_illustrated_answer_for_changed_pixels() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    files(dir, &["web/src/reading.ts"]);
    let evidence = photos(dir, true);
    let work = crate::workspace::landing::Work {
        task: "task".into(),
        report: "report".into(),
        commit: TRIAL.into(),
    };
    let candidate = Integration {
        final_check: true,
        resumed: false,
        work: &work,
        head: HEAD,
        base: BASE,
        tree: TREE,
    };
    let hold = dir.join("hold");
    let submit_view = |view: &Value| {
        submit(
            &github(&dir.join("gh")),
            &hold,
            "task",
            7,
            false,
            Source::Queue(&candidate),
            || Ok(view.clone()),
        )
    };
    let blocked = |view: &Value| {
        let checked = submit_view(view).unwrap();
        let error = checked["reason"].as_str().unwrap();
        assert!(error.contains("decision clear=false"), "{error}");
        assert!(!hold.exists() && !dir.join("sent").exists());
    };
    let mut view = workspace();
    view["journal"]["tasks"][0]["reports"][0]["commit"] = json!(TRIAL);
    blocked(&view);
    approve(&mut view);
    // Use the same measured evidence for the missing attachment at the JSON boundary.
    // changed_pixels_need_a_choice covers the no-choice cases for both submit paths.
    let current = report(&view, "task").unwrap();
    assert!(!decision_for(&view, "task", current, &evidence, false, HEAD).unwrap());
    view["questions"][0]["images"] = json!([evidence["images"][0]["id"]]);
    view["comments"][0]["body"] = json!(format!("Install {TRIAL}"));
    blocked(&view);
    view["comments"][0]["body"] = json!(format!("Install {HEAD}"));
    let result = submit_view(&view).unwrap();
    assert_eq!(result["merged"], MERGED);
    assert_eq!(result["screens"], evidence);
}

#[test]
fn stale_and_incomplete_evidence_never_clear_a_web_change() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    files(dir, &["web/src/reading.ts"]);
    let mut evidence = photos(dir, false);
    let root = dir.join("ac-screens").join(TRIAL);
    evidence["base"] = json!(MERGED);
    store(&root, "screens.json", evidence.clone());
    let error = run(dir, &workspace()).unwrap_err().to_string();
    assert!(error.contains("no longer matches"), "{error}");
    evidence["base"] = json!(BASE);
    store(&root, "screens.json", evidence);
    let file = root.join("after/level0-390x844-touch.png");
    fs::copy(root.join("after/level0-1280x800.png"), &file).unwrap();
    assert!(
        run(dir, &workspace())
            .unwrap_err()
            .to_string()
            .contains("390x844")
    );
    fs::remove_file(file).unwrap();
    assert!(run(dir, &workspace()).is_err());
    assert!(!dir.join("hold").exists() && !dir.join("sent").exists());
}
