use super::sandbox::Sandbox;
use std::os::unix::fs::PermissionsExt;

fn run(sandbox: &Sandbox, args: &[&str]) -> (bool, String) {
    let output = sandbox.command().args(args).output().unwrap();
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

#[test]
fn init_check_names_muse_extension_drift_at_the_installed_revision() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let rev = super::sandbox::git_repo(root);
    let store = root.join("store");
    std::fs::create_dir_all(store.join("runtime/releases").join(&rev)).unwrap();
    std::os::unix::fs::symlink(
        store.join("runtime/releases").join(&rev),
        store.join("runtime/current"),
    )
    .unwrap();
    let sandbox = Sandbox::open(root);
    let overlord = root.join("overlord");
    let installed = overlord.join("extensions/muse");
    std::fs::create_dir_all(&installed).unwrap();
    std::fs::write(
        overlord.join("extensions.json"),
        "{\"extensions\":{\"muse\":{\"enabled\":true}}}",
    )
    .unwrap();
    for file in ["extension.json", "observe.py"] {
        std::fs::copy(
            repo.join("extensions/muse").join(file),
            installed.join(file),
        )
        .unwrap();
    }
    std::fs::set_permissions(
        installed.join("extension.json"),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    std::fs::set_permissions(
        installed.join("observe.py"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let file = root.join("workspace.env");
    let file_text = file.to_str().unwrap().to_owned();
    let (ok, stdout) = run(
        &sandbox,
        &[
            "workspace",
            "init",
            &file_text,
            "--machine",
            "vinc",
            "--tailnet",
            "tailaaa.ts.net",
            "--login",
            "a@x",
            "--main",
            "main",
            "--store",
            store.to_str().unwrap(),
            "--assets",
            root.join("assets").to_str().unwrap(),
            "--bind",
            "127.0.0.1:4817",
            "--overlord",
            "http://127.0.0.1:9",
            "--cli",
            "codex",
            "--account",
            "codex2",
        ],
    );
    assert!(ok, "init writes the file: {stdout}");
    std::fs::write(
        &file,
        format!(
            "{}\nAC_REPOSITORY={}\n",
            std::fs::read_to_string(&file).unwrap(),
            repo.display()
        ),
    )
    .unwrap();
    sandbox.tailscale("{\"MagicDNSSuffix\":\"tailaaa.ts.net\",\"Self\":{\"HostName\":\"vinc\"}}");
    let check = |overlord_dir: &std::path::Path| {
        sandbox
            .command()
            .env("OVERLORD_CONFIG_DIR", overlord_dir)
            .args(["workspace", "init", &file_text, "--check"])
            .output()
            .unwrap()
    };
    let clean = check(&overlord);
    assert!(
        clean.status.success(),
        "synced extension checks clean: {}",
        String::from_utf8_lossy(&clean.stdout)
    );
    // Same content with different permissions is not drift.
    std::fs::set_permissions(
        installed.join("extension.json"),
        std::fs::Permissions::from_mode(0o664),
    )
    .unwrap();
    std::fs::set_permissions(
        installed.join("observe.py"),
        std::fs::Permissions::from_mode(0o775),
    )
    .unwrap();
    let same = check(&overlord);
    assert!(
        same.status.success(),
        "permission-only differences are clean: {}",
        String::from_utf8_lossy(&same.stdout)
    );
    std::fs::write(installed.join("observe.py"), "old\n").unwrap();
    let drifted = check(&overlord);
    let out = String::from_utf8_lossy(&drifted.stdout).into_owned();
    assert!(!drifted.status.success(), "drift fails: {out}");
    assert!(
        out.contains("MISMATCH extensions/muse")
            && out.contains("observe.py")
            && out.contains(&installed.display().to_string()),
        "names file and installed path: {out}"
    );
    std::fs::copy(
        repo.join("extensions/muse/observe.py"),
        installed.join("observe.py"),
    )
    .unwrap();
    std::fs::set_permissions(
        installed.join("observe.py"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    std::fs::write(installed.join("extension.json"), "{}").unwrap();
    let manifest = check(&overlord);
    let out = String::from_utf8_lossy(&manifest.stdout).into_owned();
    assert!(
        out.contains("MISMATCH extensions/muse") && out.contains("extension.json"),
        "names manifest: {out}"
    );
    assert!(
        out.contains("/api/ext/reload"),
        "names the reload step: {out}"
    );
    std::fs::copy(
        repo.join("extensions/muse/extension.json"),
        installed.join("extension.json"),
    )
    .unwrap();
    std::fs::set_permissions(
        installed.join("extension.json"),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    std::fs::write(
        repo.join("extensions/muse/observe.py"),
        "dirty working tree\n",
    )
    .unwrap();
    let dirty = check(&overlord);
    assert!(
        dirty.status.success(),
        "a dirty working tree does not count as drift: {}",
        String::from_utf8_lossy(&dirty.stdout)
    );
    std::fs::write(
        repo.join("extensions/muse/observe.py"),
        "#!/usr/bin/env python3\nnew\n",
    )
    .unwrap();
    let without_repo = std::fs::read_to_string(&file)
        .unwrap()
        .lines()
        .filter(|line| !line.starts_with("AC_REPOSITORY="))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    std::fs::write(&file, &without_repo).unwrap();
    let unverified = check(&overlord);
    let out = String::from_utf8_lossy(&unverified.stdout).into_owned();
    assert!(
        out.contains("UNVERIFIED extensions/muse"),
        "a registered machine without a checkout is not silent: {out}"
    );
    let empty = root.join("overlord-empty");
    std::fs::create_dir_all(&empty).unwrap();
    std::fs::write(
        &file,
        format!("{}\nAC_REPOSITORY={}\n", without_repo, repo.display()),
    )
    .unwrap();
    std::fs::write(installed.join("observe.py"), "old\n").unwrap();
    let quiet = check(&empty);
    assert!(
        quiet.status.success(),
        "an unregistered machine is quiet: {}",
        String::from_utf8_lossy(&quiet.stdout)
    );
}
