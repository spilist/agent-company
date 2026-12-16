use super::*;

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
    for (new, old) in [
        ("docs/Guide.md", "web/page.svelte"),
        ("web/tests/page.ts", "web/src/page.ts"),
        ("web/src/page.ts", "web/tests/page.ts"),
        ("web/page.svelte", "web/Guide.md"),
    ] {
        store(
            dir,
            "files",
            json!([{"filename":new,"previous_filename":old,"status":"renamed"}]),
        );
        let err = run(dir, &view).unwrap_err().to_string();
        assert!(err.contains(&format!("ac worker screens {TRIAL}")), "{err}");
        assert!(!dir.join("hold").exists() && !dir.join("sent").exists());
    }
    files(
        dir,
        &[
            "web/Journal.md",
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
    let blocked = |view: &Value| {
        let error = run(dir, view).unwrap_err().to_string();
        assert!(error.contains("decision clear=false"), "{error}");
        assert!(!dir.join("hold").exists() && !dir.join("sent").exists());
    };
    blocked(&view);
    approve(&mut view);
    let plain = view["questions"][0].clone();
    view["questions"][0]["images"] = json!([id]);
    view["questions"].as_array_mut().unwrap().push(plain);
    blocked(&view);
    view["questions"].as_array_mut().unwrap().reverse();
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
    blocked(&view);
    view["questions"][0]["images"] = json!([evidence["images"][0]["id"]]);
    view["comments"][0]["body"] = json!(format!("Install {TRIAL}"));
    blocked(&view);
    view["comments"][0]["body"] = json!(format!("Install {HEAD}"));
    assert_eq!(submit_view(&view).unwrap()["screens"], evidence);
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

#[test]
fn renamed_document_with_missing_source_cannot_hide_web_code() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    store(
        dir,
        "files",
        json!([{"status":"renamed","filename":"docs/Guide.md","previous_filename":null}]),
    );
    let result = run(dir, &workspace());
    assert!(
        !dir.join("hold").exists() && !dir.join("sent").exists(),
        "{result:?}"
    );
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("previous_filename")
    );
}

#[test]
fn vendored_viewport_and_moves_require_a_comparison() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    let viewport = "vendor/overlord/web/src/viewport.ts";
    for file in [
        json!({"filename":viewport,"status":"modified"}),
        json!({"filename":"docs/Guide.md","status":"renamed","previous_filename":viewport}),
    ] {
        store(dir, "files", json!([file]));
        let result = run(dir, &workspace());
        assert!(
            !dir.join("hold").exists() && !dir.join("sent").exists(),
            "{result:?}"
        );
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("ac worker screens")
        );
    }
    files(dir, &["vendor/overlord/web/Guide.md"]);
    assert_eq!(run(dir, &workspace()).unwrap()["merged"], MERGED);
}
