use super::*;

fn fixture() -> Workspace {
    let mut w = Workspace::empty();
    let source = w.directory.path().join("files");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("example.txt"), b"seekable example bytes").unwrap();
    std::fs::write(
        source.join("active.html"),
        b"<script>window.unsafeFile=true</script>",
    )
    .unwrap();
    std::fs::write(source.join("relative.md"),"# Report\n\n[Source](example.txt)\n\n<script>window.unsafeFile=true</script>\n\n![Remote](https://foreign.test/image.png)").unwrap();
    std::fs::write(w.directory.path().join("original.md"), "Original report").unwrap();
    std::fs::write(w.directory.path().join("private.jsonl"), "PRIVATE-SENTINEL").unwrap();
    std::fs::write(
        w.directory.path().join("files.json"),
        json!({"host":"fixture","roots":[
            {"id":"source","label":"Files","path":source},
            {"id":"report","label":"Original report","path":w.directory.path().join("original.md")}
        ]})
        .to_string(),
    )
    .unwrap();
    w.start();
    w
}
fn token(w: &Workspace) -> String {
    std::fs::read_to_string(w.credential("commander")).unwrap()
}
fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into()
}
fn get(w: &Workspace, path: &str, credential: &str) -> Value {
    agent()
        .get(format!("{}/api/files/{path}", w.endpoint))
        .header("authorization", format!("Bearer {credential}"))
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap()
}
fn ranged(method: &str, url: &str, cookie: &str) -> ureq::http::Response<ureq::Body> {
    let client = agent();
    let request = if method == "HEAD" {
        client.head(url)
    } else {
        client.get(url)
    };
    request
        .header("cookie", cookie)
        .header("range", "bytes=0-7")
        .call()
        .unwrap()
}
fn lifecycle(w: &Workspace, credential: &str, body: Value) -> ureq::http::Response<ureq::Body> {
    agent()
        .post(format!("{}/api/files/session", w.endpoint))
        .header("authorization", format!("Bearer {credential}"))
        .send_json(body)
        .unwrap()
}
fn activated(w: &Workspace, credential: &str) -> (String, String) {
    let mut reserved = lifecycle(w, credential, json!({"action":"reserve"}));
    assert!(reserved.headers().get("set-cookie").is_none());
    let id = reserved.body_mut().read_json::<Value>().unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let activated = lifecycle(w, credential, json!({"action":"activate","id":id}));
    assert_eq!(activated.status(), 200);
    let cookie = activated.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    (id, cookie)
}

#[test]
#[cfg(target_os = "linux")]
fn file_http_requires_versions_and_scope_and_reuses_native_range() {
    let w = fixture();
    let credential = token(&w);
    assert_eq!(
        agent()
            .get(format!("{}/api/files/roots", w.endpoint))
            .call()
            .unwrap()
            .status(),
        401
    );
    let meta = get(&w, "entry?root=source&path=example.txt", &credential);
    let version = meta["version"].as_str().unwrap();
    let (id, cookie) = activated(&w, &credential);
    assert_eq!(
        agent()
            .get(format!("{}/api/state", w.endpoint))
            .header("cookie", &cookie)
            .call()
            .unwrap()
            .status(),
        401
    );
    let base = format!("{}/api/files/view/{id}/source?path=example.txt", w.endpoint);
    for method in ["GET", "HEAD"] {
        for suffix in [
            "".to_owned(),
            "&version=bad".to_owned(),
            format!("&version={}", "0".repeat(64)),
        ] {
            let response = ranged(method, &format!("{base}{suffix}"), &cookie);
            assert_eq!(
                response.status().as_u16(),
                if suffix.len() > 20 { 409 } else { 400 },
                "{method} {suffix}"
            );
        }
    }
    assert_eq!(
        agent()
            .get(format!("{base}&version={version}"))
            .call()
            .unwrap()
            .status(),
        401
    );
    let mut response = agent()
        .get(format!("{base}&version={version}"))
        .header("cookie", &cookie)
        .header("range", "bytes=0-7")
        .call()
        .unwrap();
    assert_eq!(response.status(), 206);
    assert_eq!(response.headers()["content-range"], "bytes 0-7/22");
    assert_eq!(response.body_mut().read_to_vec().unwrap(), b"seekable");
    let html = get(&w, "entry?root=source&path=active.html", &credential);
    let response = agent()
        .get(format!(
            "{}/api/files/view/{id}/source?path=active.html&version={}",
            w.endpoint,
            html["version"].as_str().unwrap()
        ))
        .header("cookie", &cookie)
        .call()
        .unwrap();
    assert!(
        response.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .starts_with("attachment")
    );
    assert_eq!(
        response.headers()["content-type"],
        "application/octet-stream"
    );
    assert_eq!(
        response.headers()["content-security-policy"],
        "sandbox; default-src 'none'"
    );
    let report = get(&w, "entry?root=report", &credential);
    assert_eq!(report["kind"], "markdown");
    assert_eq!(
        agent()
            .get(format!(
                "{}/api/files/entry?root=report&path=private.jsonl",
                w.endpoint
            ))
            .header("authorization", format!("Bearer {credential}"))
            .call()
            .unwrap()
            .status(),
        403
    );
    let reference = w
        .directory
        .path()
        .join("private.jsonl")
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        agent()
            .get(format!("{}/api/files/resolve", w.endpoint))
            .query("reference", reference)
            .header("authorization", format!("Bearer {credential}"))
            .call()
            .unwrap()
            .status(),
        403
    );
    let md = get(&w, "entry?root=source&path=relative.md", &credential);
    for (suffix, status) in [
        ("".to_owned(), 400),
        ("&version=bad".to_owned(), 400),
        (format!("&version={}", "0".repeat(64)), 409),
    ] {
        assert_eq!(
            agent()
                .get(format!(
                    "{}/api/files/text?root=source&path=relative.md&view={id}{suffix}",
                    w.endpoint
                ))
                .header("authorization", format!("Bearer {credential}"))
                .call()
                .unwrap()
                .status()
                .as_u16(),
            status
        );
    }
    let text = get(
        &w,
        &format!(
            "text?root=source&path=relative.md&version={}&view={id}",
            md["version"].as_str().unwrap()
        ),
        &credential,
    );
    assert!(text["html"].as_str().unwrap().contains("file_root=source"));
    assert!(!text["html"].as_str().unwrap().contains("<script>"));
    assert!(
        !text["html"]
            .as_str()
            .unwrap()
            .contains("src=\"https://foreign")
    );
    std::fs::write(w.directory.path().join("files/example.txt"), "new contents").unwrap();
    assert_eq!(
        agent()
            .get(format!("{base}&version={version}"))
            .header("cookie", &cookie)
            .call()
            .unwrap()
            .status(),
        409
    );
    std::fs::write(w.credential("commander"), "0".repeat(64)).unwrap();
    assert_eq!(
        agent()
            .get(format!("{base}&version={version}"))
            .header("cookie", &cookie)
            .call()
            .unwrap()
            .status(),
        401
    );
}

#[test]
#[cfg(target_os = "linux")]
fn exact_file_replaced_by_a_directory_exposes_no_metadata_or_listing() {
    let w = fixture();
    let credential = token(&w);
    let original = w.directory.path().join("original.md");
    let entry = get(&w, "entry?root=report", &credential);
    assert_eq!(entry["kind"], "markdown");
    let (id, cookie) = activated(&w, &credential);
    std::fs::rename(&original, w.directory.path().join("old-report.md")).unwrap();
    std::fs::create_dir(&original).unwrap();
    std::fs::write(original.join("private-child.txt"), "PRIVATE-SENTINEL").unwrap();
    for route in ["entry?root=report", "list?root=report"] {
        let mut response = agent()
            .get(format!("{}/api/files/{route}", w.endpoint))
            .header("authorization", format!("Bearer {credential}"))
            .call()
            .unwrap();
        assert_eq!(response.status(), 415);
        let body: Value = response.body_mut().read_json().unwrap();
        assert_eq!(body["code"], "unsupported");
        assert!(body.get("scanned").is_none());
        assert!(body.get("entries").is_none());
    }
    let response = agent()
        .get(format!("{}/api/files/resolve", w.endpoint))
        .query("reference", original.to_str().unwrap())
        .header("authorization", format!("Bearer {credential}"))
        .call()
        .unwrap();
    assert_eq!(response.status(), 415);
    let url = format!(
        "{}/api/files/view/{id}/report?version={}",
        w.endpoint,
        entry["version"].as_str().unwrap()
    );
    for method in ["GET", "HEAD"] {
        assert_eq!(ranged(method, &url, &cookie).status(), 415);
    }
}

#[test]
#[cfg(target_os = "linux")]
fn file_http_moved_directory_discards_cursor_and_rejects_later_reads() {
    let w = fixture();
    let credential = token(&w);
    let directory = w.directory.path().join("files/moving");
    std::fs::create_dir(&directory).unwrap();
    for i in 0..220 {
        std::fs::write(directory.join(format!("entry-{i}.txt")), "INSIDE").unwrap();
    }
    let observation = get(&w, "entry?root=source&path=moving/entry-0.txt", &credential);
    let listing = get(&w, "list?root=source&path=moving", &credential);
    assert_eq!(listing["entries"].as_array().unwrap().len(), 200);
    let (id, cookie) = activated(&w, &credential);
    let moved = w.directory.path().join("outside");
    std::fs::rename(&directory, &moved).unwrap();
    std::fs::write(moved.join("entry-0.txt"), "OUTSIDE-SENTINEL").unwrap();
    std::fs::write(moved.join("OUTSIDE-NAME.txt"), "private").unwrap();
    let mut response = agent()
        .get(format!("{}/api/files/list", w.endpoint))
        .query("root", "source")
        .query("path", "moving")
        .query("cursor", listing["next"].as_str().unwrap())
        .header("authorization", format!("Bearer {credential}"))
        .call()
        .unwrap();
    assert!(response.status().is_client_error());
    assert!(
        !response
            .body_mut()
            .read_to_string()
            .unwrap()
            .contains("OUTSIDE")
    );
    std::os::unix::fs::symlink(&moved, &directory).unwrap();
    let url = format!(
        "{}/api/files/view/{id}/source?path=moving/entry-0.txt&version={}",
        w.endpoint,
        observation["version"].as_str().unwrap()
    );
    for method in ["GET", "HEAD"] {
        let mut response = ranged(method, &url, &cookie);
        assert_eq!(response.status(), 403);
        assert!(
            !response
                .body_mut()
                .read_to_string()
                .unwrap()
                .contains("OUTSIDE")
        );
    }
}

#[test]
#[cfg(target_os = "linux")]
fn file_http_late_cookie_and_renewal_cannot_restore_a_closed_session() {
    let w = fixture();
    let credential = token(&w);
    let meta = get(&w, "entry?root=source&path=example.txt", &credential);
    let (id, cookie) = activated(&w, &credential);
    let delayed = lifecycle(&w, &credential, json!({"action":"renew","id":id}));
    let delayed_cookie = delayed.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    assert_eq!(
        lifecycle(&w, &credential, json!({"action":"close","id":id})).status(),
        200
    );
    for cookie in [cookie, delayed_cookie] {
        for method in ["GET", "HEAD"] {
            let url = format!(
                "{}/api/files/view/{id}/source?path=example.txt&version={}",
                w.endpoint,
                meta["version"].as_str().unwrap()
            );
            let response = ranged(method, &url, &cookie);
            assert_eq!(response.status(), 401);
        }
    }
    for action in ["activate", "renew"] {
        assert_eq!(
            lifecycle(&w, &credential, json!({"action":action,"id":id})).status(),
            401
        );
    }
    assert_eq!(
        lifecycle(&w, &credential, json!({"action":"close","id":id})).status(),
        200
    );
}
