use super::Workspace;
use serde_json::json;

#[test]
fn each_repository_lists_its_documents_from_the_checkout_this_machine_maps_it_to() {
    let mut w = Workspace::empty();
    let (kept, other) = (
        w.directory.path().join("kept"),
        w.directory.path().join("other"),
    );
    std::fs::create_dir_all(kept.join("docs")).unwrap();
    std::fs::write(kept.join("docs/Kept.md"), "What is kept.\n").unwrap();
    std::fs::write(
        kept.join("docs/Areas.yaml"),
        "areas:\n  - id: first\n    name: First area\n",
    )
    .unwrap();
    std::fs::create_dir_all(other.join("docs")).unwrap();
    std::fs::write(other.join("docs/Other.md"), "What the other keeps.\n").unwrap();
    let kept = kept.canonicalize().unwrap();
    let absent = w.directory.path().join("absent");
    std::fs::write(
        w.directory.path().join("repositories.json"),
        json!({"ac": kept, "overlord": other, "gone": absent}).to_string(),
    )
    .unwrap();
    w.start();
    for (slug, remote) in [("overlord", Some("git@example.test:o.git")), ("gone", None)] {
        w.apply(
            &format!("repository-{slug}"),
            "commander",
            json!({"operation":"repository","slug":slug,"remote":remote,"reason":"Fixture repository"}),
        );
    }
    let view = w.show();
    let seen: Vec<_> = view["repositories"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["slug"].as_str().unwrap(),
                r["checkout"].as_bool().unwrap(),
                r["areas"].as_array().unwrap().len(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [("ac", true, 1), ("overlord", true, 0), ("gone", false, 0)]
    );
    let links = view["links"].as_array().unwrap();
    let document = |repository: &str, title: &str| {
        links.iter().any(|link| {
            link["repository"] == repository
                && link["title"] == title
                && link["group"] == "Documents"
        })
    };
    assert!(
        document("ac", "Kept") && document("overlord", "Other"),
        "{links:?}"
    );
    assert!(
        !links.iter().any(|link| link["repository"] == "gone"),
        "{links:?}"
    );
    let keys: Vec<_> = view["boards"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["area:ac:first", "other"]);
}

#[cfg(target_os = "linux")]
#[test]
fn repository_files_refuse_workers_hidden_paths_and_symlink_escapes() {
    use std::os::unix::fs::symlink;
    let mut w = Workspace::empty();
    let checkout = w.directory.path().join("checkout");
    let outside = w.directory.path().join("outside");
    std::fs::create_dir_all(checkout.join("docs")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(checkout.join("docs/public.txt"), "public").unwrap();
    std::fs::write(
        checkout.join("docs/readme.md"),
        "# Hello\n<script>alert(1)</script>",
    )
    .unwrap();
    std::fs::write(checkout.join("docs/image.png"), b"\x89PNG\r\n\x1a\nfixture").unwrap();
    std::fs::write(checkout.join(".secret"), "hidden").unwrap();
    std::fs::write(outside.join("secret.txt"), "outside").unwrap();
    symlink(&outside, checkout.join("escape")).unwrap();
    symlink(outside.join("secret.txt"), checkout.join("link.txt")).unwrap();
    std::fs::write(
        w.directory.path().join("repositories.json"),
        json!({"ac": &checkout}).to_string(),
    )
    .unwrap();
    w.start();
    w.apply("worker-a", "commander", json!({"operation":"register","session":"worker-a","engine":"codex","provider_session":"fixture-worker-a","label":"worker-a"}));
    w.issue_key("worker-a");
    let request = |actor: &str, path: &str| {
        let request = w.http.get(format!("{}/api/{path}", w.endpoint));
        let request = request.header("Authorization", w.authorization(actor));
        request.call().unwrap()
    };
    let read = |path: &str| -> serde_json::Value {
        let mut answer = request("commander", path);
        answer.body_mut().read_json().unwrap()
    };
    assert_eq!(
        request("worker-a", "repo-files?repo=ac").status().as_u16(),
        403
    );
    let listing = read("repo-files?repo=ac");
    let entries = listing["entries"].as_array().unwrap();
    assert!(entries.iter().any(|entry| entry["name"] == "docs"));
    assert!(
        !entries
            .iter()
            .any(|entry| [".secret", "escape", "link.txt"]
                .contains(&entry["name"].as_str().unwrap()))
    );
    let search = read("repo-files?repo=ac&q=public");
    assert_eq!(search["entries"][0]["path"], "docs/public.txt");
    let markdown = read("repo-file?repo=ac&path=docs%2Freadme.md");
    assert!(
        markdown["html"]
            .as_str()
            .unwrap()
            .contains("<h1>Hello</h1>")
    );
    assert!(!markdown["html"].as_str().unwrap().contains("<script>"));
    let image = read("repo-file?repo=ac&path=docs%2Fimage.png");
    assert_eq!(image["mime"], "image/png");
    let content = read("repo-file?repo=ac&path=docs%2Fpublic.txt");
    assert_eq!(content["text"], "public");
    for path in [
        ".secret",
        "..%2Foutside%2Fsecret.txt",
        "escape%2Fsecret.txt",
        "link.txt",
    ] {
        assert_ne!(
            request("commander", &format!("repo-file?repo=ac&path={path}"))
                .status()
                .as_u16(),
            200,
            "{path}"
        );
    }
    std::fs::rename(&checkout, w.directory.path().join("displaced")).unwrap();
    symlink(&outside, &checkout).unwrap();
    assert_ne!(
        request("commander", "repo-file?repo=ac&path=secret.txt")
            .status()
            .as_u16(),
        200
    );
    assert_ne!(
        request("commander", "repo-files?repo=unregistered")
            .status()
            .as_u16(),
        200
    );
}

#[path = "web_boundary.rs"]
mod web_boundary;

#[test]
fn the_board_frame_policy_uses_the_canonical_board_overlord_page() {
    let mut w = Workspace::empty();
    std::fs::write(w.directory.path().join("overlord"), "http://127.0.0.1:7378").unwrap();
    std::fs::write(
        w.directory.path().join("board-overlord-page"),
        "https://main.tail.test:7377\n",
    )
    .unwrap();
    w.start();
    let response = w
        .http
        .get(format!("{}/", w.endpoint))
        .call()
        .expect("board response");
    let policy = response
        .headers()
        .get("content-security-policy")
        .expect("content security policy")
        .to_str()
        .unwrap();
    assert!(
        policy.contains("frame-src https://main.tail.test:7377;"),
        "{policy}"
    );
    assert!(
        !policy.contains("frame-src https://overlord.test;"),
        "{policy}"
    );
}
