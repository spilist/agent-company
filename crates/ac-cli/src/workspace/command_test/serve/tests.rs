use super::super::Workspace;
use serde_json::json;
use std::process::{Command, Stdio};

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
    for (slug, remote) in [
        ("overlord", Some("https://example.test/o.git")),
        ("gone", None),
    ] {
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

#[test]
fn terminal_sidebar_rejects_worker_credentials() {
    let w = Workspace::new();
    let key = std::fs::read_to_string(w.credential("worker-a")).unwrap();
    for route in ["sidebar", "quotas"] {
        let response = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .new_agent()
            .get(format!("{}/api/{route}", w.endpoint))
            .header("Authorization", format!("Bearer {key}"))
            .call()
            .unwrap();
        assert_eq!(response.status().as_u16(), 403);
    }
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
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("worker-a")
            .stdout(Stdio::null())
            .status()
            .unwrap()
            .success()
    );
    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .new_agent();
    let request = |key: &str, path: &str| {
        agent
            .get(format!("{}/api/{path}", w.endpoint))
            .header(
                "Authorization",
                format!(
                    "Bearer {}",
                    std::fs::read_to_string(w.credential(key)).unwrap()
                ),
            )
            .call()
            .unwrap()
    };
    assert_eq!(
        request("worker-a", "repo-files?repo=ac").status().as_u16(),
        403
    );
    let listing: serde_json::Value = request("commander", "repo-files?repo=ac")
        .body_mut()
        .read_json()
        .unwrap();
    let entries = listing["entries"].as_array().unwrap();
    assert!(entries.iter().any(|entry| entry["name"] == "docs"));
    assert!(
        !entries
            .iter()
            .any(|entry| [".secret", "escape", "link.txt"]
                .contains(&entry["name"].as_str().unwrap()))
    );
    let search: serde_json::Value = request("commander", "repo-files?repo=ac&q=public")
        .body_mut()
        .read_json()
        .unwrap();
    assert_eq!(search["entries"][0]["path"], "docs/public.txt");
    let markdown: serde_json::Value =
        request("commander", "repo-file?repo=ac&path=docs%2Freadme.md")
            .body_mut()
            .read_json()
            .unwrap();
    assert!(
        markdown["html"]
            .as_str()
            .unwrap()
            .contains("<h1>Hello</h1>")
    );
    assert!(!markdown["html"].as_str().unwrap().contains("<script>"));
    let image: serde_json::Value = request("commander", "repo-file?repo=ac&path=docs%2Fimage.png")
        .body_mut()
        .read_json()
        .unwrap();
    assert_eq!(image["mime"], "image/png");
    let content: serde_json::Value =
        request("commander", "repo-file?repo=ac&path=docs%2Fpublic.txt")
            .body_mut()
            .read_json()
            .unwrap();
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
