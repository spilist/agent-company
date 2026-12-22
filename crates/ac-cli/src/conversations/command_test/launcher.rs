use super::{executable, recent};
use serde_json::{Value, json};
use std::{
    io::Write,
    os::unix::fs::symlink,
    process::{Command, Stdio},
};

fn run_launcher(root: &std::path::Path, provider: &str, prompt: &str) -> String {
    run_event(root, provider, prompt, "UserPromptSubmit")
}

fn run_event(root: &std::path::Path, provider: &str, prompt: &str, name: &str) -> String {
    let settings = if provider == "codex" {
        include_str!("../../../../../.codex/hooks.json")
    } else {
        include_str!("../../../../../.claude/settings.json")
    };
    let config: Value = serde_json::from_str(settings).unwrap();
    let args = config["hooks"][name][0]["hooks"][0]["command"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .collect::<Vec<_>>();
    let action = if name == "UserPromptSubmit" {
        "launch"
    } else {
        "pending"
    };
    assert_eq!(args, ["ac", "conversations", action, provider]);
    let mut child = Command::new(args[0])
        .env("PATH", root)
        .args(&args[1..])
        .current_dir(root.join("nested"))
        .env("HOME", root)
        .env("XDG_STATE_HOME", root)
        .env("XDG_RUNTIME_DIR", root.join("run"))
        .env("AC_CONTEXT_GOAL", "shared")
        .env("CLAUDE_PROJECT_DIR", root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(prompt.as_bytes());
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

fn age(root: &std::path::Path) {
    let memory = root.join("run/agent-company/context-fault");
    for session in std::fs::read_dir(memory).unwrap() {
        for file in std::fs::read_dir(session.unwrap().path()).unwrap() {
            let path = file.unwrap().path();
            let aged: String = std::fs::read_to_string(&path)
                .unwrap()
                .lines()
                .map(|line| {
                    let mut words = line.splitn(4, ' ');
                    let [channel, kind, seen, detail] = [(); 4].map(|()| words.next().unwrap());
                    let quiet = seen.trim_end_matches('+');
                    let mark = &seen[quiet.len()..];
                    let seen = quiet.parse::<u64>().unwrap() - 600;
                    format!("{channel} {kind} {seen}{mark} {detail}\n")
                })
                .collect();
            std::fs::write(path, aged).unwrap();
        }
    }
}

fn seal_sources(root: &std::path::Path, dir: &std::path::Path) {
    use sha2_10::{Digest, Sha256};
    std::fs::create_dir(root.join("crates")).unwrap();
    let mut manifest = String::new();
    for file in [
        ".claude/settings.json",
        ".codex/hooks.json",
        "vendor/overlord/src/file_state/input_box/row.rs",
        "tools/xtask/main.rs",
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
    ] {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
        manifest.push_str(&format!("{:x}  {file}\n", Sha256::digest(b"")));
    }
    std::fs::write(dir.join("source.manifest"), manifest).unwrap();
}

fn launcher_tree() -> (tempfile::TempDir, std::path::PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let tree = recent::worktree(tmp.path());
    let root = tree.clone();
    let dir = root.join(".tools/context-generations/gen.test");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir(root.join("nested")).unwrap();
    symlink(
        "context-generations/gen.test",
        root.join(".tools/context-current"),
    )
    .unwrap();
    symlink(env!("CARGO_BIN_EXE_ac"), root.join("ac")).unwrap();
    (tmp, root)
}

#[test]
fn each_launcher_session_gets_its_first_warning_and_repeats_stay_quiet() {
    let (_tmp, root) = launcher_tree();
    let event = |session: &str| {
        json!({"hook_event_name":"UserPromptSubmit","session_id":session,"turn_id":"t","prompt":"captured"})
            .to_string()
    };
    let first = run_launcher(&root, "codex", &event("session-a"));
    assert!(first.contains("unavailable"), "{first}");
    assert_eq!(
        run_launcher(&root, "codex", &event("session-a")),
        "",
        "repeat A is quiet"
    );
    let second = run_launcher(&root, "codex", &event("session-b"));
    assert!(
        second.contains("unavailable"),
        "B has its own first warning: {second}"
    );
    assert_eq!(
        run_launcher(&root, "codex", &event("session-b")),
        "",
        "repeat B is quiet"
    );
    assert_eq!(
        run_launcher(&root, "codex", &event("session-a")),
        "",
        "A stays quiet"
    );
    assert!(
        run_launcher(&root, "codex", "").contains("unavailable"),
        "missing identity is not yet warned"
    );
}

#[test]
fn a_launcher_failure_alternating_with_successes_is_told_once() {
    use sha2_10::{Digest, Sha256};
    use std::os::unix::fs::PermissionsExt;
    let (_tmp, root) = launcher_tree();
    let dir = root.join(".tools/context-generations/gen.test");
    let binary = dir.join("ac-context");
    executable::install("/usr/bin/true", &binary);
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
    seal_sources(&root, &dir);
    let hash = Sha256::digest(std::fs::read(&binary).unwrap());
    let good = format!("{hash:x}  .tools/context-generations/gen.test/ac-context\n");
    let manifest = dir.join("binary.manifest");
    let event =
        json!({"hook_event_name":"UserPromptSubmit","session_id":"s","turn_id":"t","prompt":"p"})
            .to_string();
    let run = |content: &str| {
        std::fs::write(&manifest, content).unwrap();
        run_launcher(&root, "codex", &event)
    };
    let first = run("broken\n");
    assert!(first.contains("unavailable"), "{first}");
    for _ in 0..2 {
        let good_run = run(&good);
        assert_eq!(good_run, "", "a fresh hook is a success");
        assert_eq!(run("broken\n"), "", "the same failure after a success");
    }
    age(&root);
    let _ = run(&good);
    assert!(run("broken\n").contains("unavailable"));
    let _ = run(&good);
    age(&root);
    assert!(
        run("broken\n").contains("unavailable"),
        "back long after a quick success"
    );
}

#[test]
fn wrapper_survives_missing_target_and_reports_stale_or_missing_binary() {
    use sha2_10::{Digest, Sha256};
    use std::os::unix::fs::PermissionsExt;
    let (_tmp, root_buf) = launcher_tree();
    let root = root_buf.as_path();
    let dir = root.join(".tools/context-generations/gen.test");
    let binary = dir.join("ac-context");
    let seal = || {
        let hash = Sha256::digest(std::fs::read(&binary).unwrap());
        std::fs::write(
            dir.join("binary.manifest"),
            format!("{hash:x}  .tools/context-generations/gen.test/ac-context\n"),
        )
        .unwrap();
    };
    let run = |provider: &str, prompt: &str| run_launcher(root, provider, prompt);
    let first = json!({"hook_event_name":"SessionStart","session_id":"first","source":"startup"})
        .to_string();
    assert!(run("codex", "").contains("unavailable"));
    assert!(run("codex", &first).contains("unavailable"));
    assert_eq!(run("codex", &first), "", "the same failure is told once");
    assert!(
        run("codex", "").contains("unavailable"),
        "missing identity warns again"
    );
    let success = std::fs::read("/usr/bin/true").unwrap();
    let mut failure = std::fs::read("/usr/bin/false").unwrap();
    if failure == success {
        failure.push(b'\n');
    }
    let install = |content: &[u8]| {
        let source = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(source.path(), content).unwrap();
        executable::install(source.path(), &binary);
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    install(&success);
    seal();
    install(&failure);
    assert_eq!(
        run("codex", &first),
        "",
        "the same fault, now at verification"
    );
    assert!(!root.join(".tools/context-verified").exists());
    seal();
    assert!(run("codex", &first).contains("cannot report a stale build"));
    assert_eq!(run("codex", &first), "", "a stale hook is told once");
    assert!(root.join(".tools/context-verified").exists());
    install(&success);
    assert_eq!(run("codex", &first), "", "an unrepaired fault stays told");
    executable::install(env!("CARGO_BIN_EXE_ac"), &binary);
    assert!(
        Command::new("strip")
            .arg(&binary)
            .status()
            .unwrap()
            .success()
    );
    seal();
    seal_sources(root, &dir);
    for agent in ["codex", "claude"] {
        std::fs::write(root.join("tools/xtask/main.rs"), "").unwrap();
        assert!(run(agent, "invalid").contains("may not be captured"));
        let event = json!({"hook_event_name":"UserPromptSubmit","session_id":agent,"turn_id":"t","prompt":"captured","transcript_path":root.join("transcript")});
        let result = run(agent, &event.to_string());
        assert!(!result.contains("last verified"), "{agent}: {result}");
        std::fs::write(root.join("tools/xtask/main.rs"), "changed").unwrap();
        let mut stale = event.clone();
        stale["session_id"] = json!(format!("{agent}-stale"));
        let result = run(agent, &stale.to_string());
        assert!(result.contains("last verified"), "{agent}: {result}");
        assert!(run(agent, "invalid").contains("last verified"));
        let db =
            rusqlite::Connection::open(root.join("agent-company/codex-inputs.sqlite3")).unwrap();
        let text: String = db
            .query_row(
                "SELECT text FROM input_event WHERE session=?1",
                [agent],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(text, "captured");
        let count: i64 = db
            .query_row(
                "SELECT count(*) FROM input_event WHERE session=?1",
                [format!("{agent}-stale")],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }
    let feed = recent::read(root, &["goal", "shared"]);
    assert_eq!(feed["entries"].as_array().unwrap().len(), 4);
    assert_eq!(feed["entries"][0]["excerpt"], "captured");
    let local = recent::read(root, &["recent"]);
    assert_eq!(local["entries"], feed["entries"]);
    let nested = recent::read_in(root, &root.join("nested"), &["recent"]);
    assert_eq!(nested["entries"].as_array().unwrap().len(), 4);
    assert_eq!(nested, local);
    assert_eq!(
        recent::read_in(root, _tmp.path(), &["recent"])["entries"],
        json!([])
    );
    assert!(!root.join("target").exists());
    let git = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join("git"))
        .find(|path| path.is_file())
        .unwrap();
    symlink(git, root.join("git")).unwrap();
    std::fs::rename(root.join(".tools"), _tmp.path().join(".tools")).unwrap();
    std::fs::write(root.join("tools/xtask/main.rs"), "").unwrap();
    let prompt = json!({"hook_event_name":"UserPromptSubmit","session_id":"linked","turn_id":"t","prompt":"in the slot"}).to_string();
    let output = run("codex", &prompt);
    assert!(!output.contains("systemMessage"), "{output}");
    assert_eq!(
        recent::read(root, &["recent"])["entries"][0]["excerpt"],
        "in the slot"
    );
    std::fs::write(root.join("tools/xtask/main.rs"), "changed").unwrap();
    let markers = root.join("run/agent-company/pending");
    std::fs::create_dir_all(&markers).unwrap();
    let silent = || {
        for name in ["PreToolUse", "Stop", "PostToolBatch"] {
            std::fs::write(markers.join("linked"), "").unwrap();
            let event = json!({"hook_event_name":name,"session_id":"linked"}).to_string();
            let output = run_event(root, "claude", &event, name);
            assert!(!output.contains("last verified"), "{name}: {output}");
        }
    };
    silent();
    assert!(run("claude", &prompt).contains("last verified"));
    silent();
    let again = run("claude", &prompt);
    assert!(
        !again.contains("last verified"),
        "a compatible stale build is told once per session: {again}"
    );
    std::fs::write(root.join("tools/xtask/main.rs"), "").unwrap();
    assert!(!run("claude", &prompt).contains("last verified"));
    std::fs::write(root.join("tools/xtask/main.rs"), "changed").unwrap();
    assert!(
        !run("claude", &prompt).contains("last verified"),
        "stale again within the quiet time is the same fault"
    );
    std::fs::write(root.join("tools/xtask/main.rs"), "").unwrap();
    age(root);
    assert!(!run("claude", &prompt).contains("last verified"));
    std::fs::write(root.join("tools/xtask/main.rs"), "changed").unwrap();
    assert!(
        run("claude", &prompt).contains("last verified"),
        "a hook rebuilt for the quiet time and stale again is told anew"
    );
    std::fs::create_dir(root.join(".tools")).unwrap();
    symlink(
        "context-generations/gen.broken",
        root.join(".tools/context-current"),
    )
    .unwrap();
    assert!(run("codex", &prompt).contains("unavailable"));
    std::fs::remove_file(root.join(".tools/context-current")).unwrap();
    std::fs::write(
        root.join(".git"),
        format!("gitdir: {}\n", _tmp.path().join(".git").display()),
    )
    .unwrap();
    assert_eq!(
        run("codex", &prompt),
        "",
        "the same unavailable hook is told once"
    );
}

#[test]
fn a_stale_notice_lost_with_a_failed_hook_is_told_by_the_next_one() {
    use sha2_10::{Digest, Sha256};
    let (_tmp, root_buf) = launcher_tree();
    let root = root_buf.as_path();
    let dir = root.join(".tools/context-generations/gen.test");
    let binary = dir.join("ac-context");
    executable::install(env!("CARGO_BIN_EXE_ac"), &binary);
    assert!(
        Command::new("strip")
            .arg(&binary)
            .status()
            .unwrap()
            .success()
    );
    let hash = Sha256::digest(std::fs::read(&binary).unwrap());
    std::fs::write(
        dir.join("binary.manifest"),
        format!("{hash:x}  .tools/context-generations/gen.test/ac-context\n"),
    )
    .unwrap();
    seal_sources(root, &dir);
    std::fs::write(root.join("tools/xtask/main.rs"), "changed").unwrap();
    let prompt = json!({"hook_event_name":"UserPromptSubmit","session_id":"lost","turn_id":"t","prompt":"p","transcript_path":root.join("transcript")})
        .to_string();
    let store = root.join("agent-company/codex-inputs.sqlite3");
    let failing = || {
        let _ = std::fs::remove_file(&store);
        std::fs::create_dir_all(&store).unwrap();
        let output = run_launcher(root, "claude", &prompt);
        std::fs::remove_dir(&store).unwrap();
        output
    };
    let working = || run_launcher(root, "claude", &prompt);
    assert!(failing().contains("may not be captured"));
    assert!(working().contains("last verified"));
    assert!(!working().contains("systemMessage"));
    assert_eq!(failing(), "");
    assert!(!working().contains("systemMessage"));
}

#[test]
fn a_registration_failure_in_a_linked_checkout_is_told_again_after_a_recovery() {
    use sha2_10::{Digest, Sha256};
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let main = tmp.path().canonicalize().unwrap();
    let tree = recent::worktree(&main);
    let dir = main.join(".tools/context-generations/gen.test");
    std::fs::create_dir_all(&dir).unwrap();
    let binary = dir.join("ac-context");
    executable::install(env!("CARGO_BIN_EXE_ac"), &binary);
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
    let hash = Sha256::digest(std::fs::read(&binary).unwrap());
    std::fs::write(
        dir.join("binary.manifest"),
        format!("{hash:x}  .tools/context-generations/gen.test/ac-context\n"),
    )
    .unwrap();
    let current = main.join(".tools/context-current");
    symlink("context-generations/gen.test", current).unwrap();
    let registration = main.join(".git/worktrees/tree/gitdir");
    let good = std::fs::read_to_string(&registration).unwrap();
    let call = || {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["conversations", "launch", "claude"])
            .current_dir(&tree)
            .env("HOME", &main)
            .env("XDG_STATE_HOME", &main)
            .env("XDG_RUNTIME_DIR", main.join("run"))
            .env_remove("CLAUDE_PROJECT_DIR")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let event = json!({"hook_event_name":"UserPromptSubmit","session_id":"r","turn_id":"t","prompt":"p"});
        let _ = child
            .stdin
            .take()
            .unwrap()
            .write_all(event.to_string().as_bytes());
        String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
    };
    let break_it = || std::fs::write(&registration, "/elsewhere/.git\n").unwrap();
    break_it();
    assert!(call().contains("unavailable"));
    std::fs::write(&registration, &good).unwrap();
    assert!(!call().contains("unavailable"));
    age(&main);
    assert!(!call().contains("unavailable"));
    break_it();
    let again = call();
    assert!(again.contains("unavailable"), "{again}");
}
