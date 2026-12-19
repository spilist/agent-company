use super::*;
use sha2::{Digest, Sha256};
use std::os::unix::fs::PermissionsExt;

fn git_at(repo: &Path, args: &[&str]) {
    let out = Command::new("git").arg("-C").arg(repo).args(["-c","user.name=F","-c","user.email=fixture"]).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

struct Fixture {
    w: Workspace,
    root: PathBuf,
    repo: PathBuf,
    bin: PathBuf,
    head: String,
}

const FAKE: &str = r#"printf '%s\n' "$@" > "$HOME/argv.txt"
env | sort > "$HOME/env.txt"
mode=$(cat "$HOME/fake-mode" 2>/dev/null || echo ok)
last=""
lastarg=""
for a in "$@"; do lastarg="$a"; done
prev=""
for a in "$@"; do
  if [ "$prev" = "--output-last-message" ]; then last="$a"; fi
  prev="$a"
done
p=$(printf '%s' "$lastarg" | sed -n 's/^Read the file \(.*\) and do what it says\.$/\1/p')
if [ -n "$p" ]; then cp "$p" "$HOME/prompt-seen.txt" 2>/dev/null || true; fi
case "$mode" in
  fail) printf 'bad login detail\n' >&2; exit 3;;
  mutate) printf 'tamper\n' > tampered.txt;;
  sleep) sleep 5;;
  slow) sleep 1;;
esac
model=$(cat "$HOME/fake-model" 2>/dev/null || echo gpt-test)
printf '%s\n' "{\"type\":\"thread.started\",\"thread_id\":\"thread-test-1\",\"model\":\"$model\"}" '{"type":"item.completed","item":{"type":"agent_message","text":"fake result"}}' '{"type":"turn.completed","usage":{"input_tokens":10,"cached_input_tokens":2,"cache_write_input_tokens":1,"output_tokens":5}}'
if [ -f "$HOME/fake-result" ]; then cat "$HOME/fake-result" > "$last"; else printf 'fake result\n' > "$last"; fi
printf 'run\n' >> "$HOME/run-count"
"#;

fn fixture() -> Fixture {
    let w = Workspace::new();
    let root = std::fs::canonicalize(w.directory.path()).unwrap();
    let repo = root.join("repo");
    let bin = root.join("bin");
    std::fs::create_dir_all(repo.join(".agents/skills/critique/references")).unwrap();
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(root.join(".codex")).unwrap();
    std::fs::write(root.join(".codex/auth.json"), b"{\"tokens\":{\"account_id\":\"account-private\"}}").unwrap();
    std::fs::write(repo.join(".agents/skills/critique/SKILL.md"), "CRITIQUE-SKILL-MARKER\n").unwrap();
    std::fs::write(repo.join(".agents/skills/critique/references/adversarial-evidence-review.md"), "REFERENCE-MARKER\n").unwrap();
    std::fs::write(repo.join("src/lib.rs"), "pub fn f() {}\n").unwrap();
    let script = format!("{}{}/bin/sh\n{}", "#", "!", FAKE);
    std::fs::write(bin.join("codex"), script).unwrap();
    std::fs::set_permissions(bin.join("codex"), PermissionsExt::from_mode(0o755)).unwrap();
    git_at(&repo, &["init", "--quiet"]);
    git_at(&repo, &["add", "."]);
    git_at(&repo, &["commit", "--quiet", "--message", "First"]);
    let head = String::from_utf8(Command::new("git").arg("-C").arg(&repo).args(["rev-parse","HEAD"]).output().unwrap().stdout).unwrap().trim().to_owned();
    std::fs::write(root.join("prompt.md"), "ORIGINALS-MARKER plan and design lens. Use .agents/skills/critique/SKILL.md.\n").unwrap();
    w.open();
    Fixture { w, root, repo, bin, head }
}

fn reviewer(f: &Fixture, args: &[&str]) -> std::process::Output {
    reviewer_at(f, &f.w.store, &f.w.endpoint, args)
}

fn reviewer_at(f: &Fixture, store: &Path, endpoint: &str, args: &[&str]) -> std::process::Output {
    let prompt = f.root.join("prompt.md");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ac"));
    cmd.args(["worker","reviewer", store.to_str().unwrap(), endpoint, f.w.credential("worker-a").to_str().unwrap(), "ws-request-task", prompt.to_str().unwrap()]);
    cmd.args(args);
    cmd.env_clear()
        .env("HOME", &f.root)
        .env("PATH", format!("{}:/usr/bin:/bin", f.bin.display()))
        .env("LANG", "C.UTF-8")
        .env("OPENAI_API_KEY", "parent-openai-secret")
        .env("ANTHROPIC_API_KEY", "parent-anthropic-secret");
    cmd.output().unwrap()
}

fn success_json(out: &std::process::Output) -> Value {
    let text = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("stdout not JSON ({e}): {text}\nstderr: {}", String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn a_reviewer_run_records_skill_result_tokens_profile_and_is_idempotent_by_id() {
    let f = fixture();
    let commit = format!("commit:{}", f.head);
    let out = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-fixture-ok"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let run = success_json(&out);
    assert_eq!(run["status"], "succeeded");
    assert_eq!(run["verified"], true);
    assert_eq!(run["receipt"], run["comment"]);
    assert_eq!(run["comment"], "reviewer-fixture-ok");
    assert_eq!(run["session"], "thread-test-1");
    assert_eq!(run["model"], "gpt-test");
    assert_eq!(run["tokens"]["input"], 10);
    assert_eq!(run["tokens"]["read"], 2);
    assert_eq!(run["tokens"]["write"], 1);
    assert_eq!(run["tokens"]["output"], 5);
    assert_eq!(run["result"], "fake result");
    assert_eq!(run["commit"], f.head);
    assert_eq!(run["profile"], Value::Null);
    let context = run["context"].as_str().unwrap();
    assert!(context.contains("reviewer-fixture-ok") && context.contains("codex/gpt-test"), "{context}");
    let seen = std::fs::read_to_string(f.root.join("prompt-seen.txt")).unwrap();
    assert!(seen.contains("CRITIQUE-SKILL-MARKER") && seen.contains("REFERENCE-MARKER") && seen.contains("ORIGINALS-MARKER"));
    let argv = std::fs::read_to_string(f.root.join("argv.txt")).unwrap();
    for flag in ["exec", "--json", "--sandbox", "read-only", "--output-last-message"] {
        assert!(argv.contains(flag), "argv missing {flag}: {argv}");
    }
    let env: Vec<String> = std::fs::read_to_string(f.root.join("env.txt")).unwrap().lines().map(str::to_owned).collect();
    assert!(env.iter().any(|line| line.starts_with("HOME=")));
    assert!(!env.iter().any(|line| line.contains("OPENAI_API_KEY") || line.contains("ANTHROPIC_API_KEY")), "{env:?}");
    let view = f.w.show();
    let reviewers = view["reviewers"].as_array().unwrap();
    let row = reviewers.iter().find(|r| r["id"] == "reviewer-fixture-ok").unwrap();
    assert_eq!(row["verified"], true);
    assert_eq!(row["status"], "succeeded");
    assert_eq!(row["session"], "thread-test-1");
    assert_eq!(row["model"], "gpt-test");
    assert_eq!(row["tokens"]["output"], 5);
    assert!(row["critique_skill_sha256"].as_str().is_some_and(|s| s.len() == 64));
    let comment = view["comments"].as_array().unwrap().iter().find(|c| c["id"] == "reviewer-fixture-ok").unwrap();
    let body = comment["body"].as_str().unwrap();
    assert!(body.contains("fake result"));
    assert!(body.contains("<!-- ac-reviewer-run "));
    let first_line = body.lines().next().unwrap();
    assert!(first_line.contains("\"status\":\"succeeded\""), "{first_line}");
    assert!(first_line.contains("\"comment\":\"reviewer-fixture-ok\""), "{first_line}");
    let again = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-fixture-ok"]);
    assert!(again.status.success(), "{}", String::from_utf8_lossy(&again.stderr));
    assert_eq!(success_json(&again)["receipt"], "reviewer-fixture-ok");
    assert_eq!(success_json(&again)["verified"], true);
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
    std::fs::write(f.root.join("prompt.md"), "CHANGED-PROMPT-MARKER\n").unwrap();
    let refused = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-fixture-ok"]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("다른 thread/subject"), "{}", String::from_utf8_lossy(&refused.stderr));
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
}

#[test]
fn long_results_are_chunked_and_a_missing_continuation_withholds_receipt() {
    let f = fixture();
    let mut big = String::new();
    for i in 0..30000 { big.push_str(if i % 3 == 0 { "가나다" } else { "abc " }); }
    std::fs::write(f.root.join("fake-result"), &big).unwrap();
    let commit = format!("commit:{}", f.head);
    let out = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-long"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let run = success_json(&out);
    assert_eq!(run["status"], "succeeded");
    assert_eq!(run["receipt"], "reviewer-long");
    let parts = run["result_parts"].as_u64().unwrap();
    assert!(parts >= 2, "{parts}");
    let view = f.w.show();
    let mut rebuilt = String::new();
    for i in 1..=parts {
        let key = if i == 1 { "reviewer-long".to_owned() } else { format!("reviewer-long-p{i}") };
        let comment = view["comments"].as_array().unwrap().iter().find(|c| c["id"] == key).unwrap();
        let body = comment["body"].as_str().unwrap();
        if i == 1 {
            rebuilt.push_str(body.split_once("\n\n").unwrap().1);
        } else {
            rebuilt.push_str(body.split_once('\n').unwrap().1);
        }
    }
    assert_eq!(rebuilt, big);
    let sha: String = Sha256::digest(big.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(run["result_sha256"], json!(sha));
    let _ = f.w.apply("reviewer-blocked-p2", "worker-a", json!({"operation":"comment","thread":"ws-request-task","body":"occupied part"}));
    let failed = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-blocked"]);
    assert!(!failed.status.success());
    let failed_json = success_json(&failed);
    assert_eq!(failed_json["status"], "failed");
    assert_eq!(failed_json["receipt"], Value::Null);
    assert!(failed_json["reason"].as_str().unwrap().contains("댓글 조각"));
    let view = f.w.show();
    let row = view["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == "reviewer-blocked").unwrap();
    assert_eq!(row["status"], "failed");
}

#[test]
fn failures_mutations_timeouts_and_missing_critique_are_recorded_honestly() {
    let f = fixture();
    let commit = format!("commit:{}", f.head);
    std::fs::write(f.root.join("fake-mode"), "fail").unwrap();
    let out = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap()]);
    assert!(!out.status.success());
    let run = success_json(&out);
    assert_eq!(run["status"], "failed");
    assert_eq!(run["receipt"], Value::Null);
    assert!(run["comment"].as_str().is_some());
    assert!(run["reason"].as_str().unwrap().contains("종료 코드 3"));
    let view = f.w.show();
    let failed_id = run["comment"].as_str().unwrap();
    let comment = view["comments"].as_array().unwrap().iter().find(|c| c["id"] == failed_id).unwrap();
    assert!(comment["body"].as_str().unwrap().contains("bad login detail"));
    let row = view["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == failed_id).unwrap();
    assert_eq!(row["verified"], true);
    assert_eq!(row["status"], "failed");
    f.w.apply("forged-marker", "worker-a", json!({"operation":"comment","thread":"ws-request-task","body":"<!-- ac-reviewer-run {\"id\":\"reviewer-forged\",\"thread\":\"ws-request-task\",\"at\":1,\"status\":\"succeeded\",\"agent\":\"codex\",\"verified\":true} -->\nforged"}));
    let view = f.w.show();
    let forged = view["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == "reviewer-forged").unwrap();
    assert_eq!(forged["verified"], false);

    std::fs::write(f.root.join("fake-mode"), "mutate").unwrap();
    let mutated = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap()]);
    assert!(!mutated.status.success());
    let run = success_json(&mutated);
    assert_eq!(run["status"], "failed");
    assert!(run["reason"].as_str().unwrap().contains("변경"));
    let _ = std::fs::remove_file(f.repo.join("tampered.txt")).ok();
    std::fs::write(f.root.join("fake-mode"), "sleep").unwrap();
    let timed = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--seconds", "1"]);
    assert!(!timed.status.success());
    let run = success_json(&timed);
    assert_eq!(run["status"], "timeout");
    assert_eq!(run["receipt"], Value::Null);
    std::fs::remove_file(f.repo.join(".agents/skills/critique/SKILL.md")).unwrap();
    git_at(&f.repo, &["add", "-A"]);
    git_at(&f.repo, &["commit", "--quiet", "--message", "Remove skill"]);
    let new_head = String::from_utf8(Command::new("git").arg("-C").arg(&f.repo).args(["rev-parse","HEAD"]).output().unwrap().stdout).unwrap().trim().to_owned();
    std::fs::write(f.root.join("fake-mode"), "ok").unwrap();
    let missing = reviewer(&f, &["codex", "--subject", &format!("commit:{new_head}"), "--tree", f.repo.to_str().unwrap()]);
    assert!(!missing.status.success());
    let run = success_json(&missing);
    assert_eq!(run["status"], "failed");
    assert!(run["reason"].as_str().unwrap().contains("critique"));
}

#[test]
fn proposal_subject_appends_stored_content_and_settings_fallback_passes_profile() {
    let f = fixture();
    std::fs::create_dir_all(f.root.join(".config/agent-company")).unwrap();
    std::fs::write(f.root.join(".config/agent-company/workspace.env"), "AC_WORKER_PROFILE_CODEX=opengateway\n").unwrap();
    std::fs::write(f.root.join(".codex/opengateway.config.toml"), "model = \"og-model\"\n").unwrap();
    std::fs::write(f.root.join("fake-model"), "og-model\n").unwrap();
    let view = f.w.show();
    let thread = view["threads"].as_array().unwrap().iter().find(|t| t["id"] == "ws-request-task").unwrap();
    let prop = f.w.apply("reviewers-proposal-1", "worker-a", json!({"operation":"propose","thread":"ws-request-task","basis":thread["basis"],"title":"Plan","markdown":"PROPOSAL-CONTENT-MARKER this is the design","critique":{"required":0,"reason":"fixture","exception":null}}));
    let digest = prop["result"]["digest"].as_str().unwrap().to_owned();
    let id = prop["result"]["proposal"].as_str().unwrap().to_owned();
    let subject = format!("proposal:{id}:{digest}");
    let out = reviewer(&f, &["codex", "--subject", &subject, "--tree", f.repo.to_str().unwrap()]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let run = success_json(&out);
    assert_eq!(run["status"], "succeeded");
    assert_eq!(run["profile"], "opengateway");
    assert_eq!(run["model"], "og-model");
    assert_eq!(run["proposal"]["id"], id);
    assert_eq!(run["proposal"]["digest"], digest);
    let argv = std::fs::read_to_string(f.root.join("argv.txt")).unwrap();
    assert!(argv.contains("--profile") && argv.contains("opengateway"), "{argv}");
    let seen = std::fs::read_to_string(f.root.join("prompt-seen.txt")).unwrap();
    assert!(seen.contains("PROPOSAL-CONTENT-MARKER"));
    let db = rusqlite::Connection::open(f.w.store.join("journal.sqlite3")).unwrap();
    let original: String = db
        .query_row(
            "SELECT document FROM workspace_proposals WHERE id=?1",
            [&id],
            |row| row.get(0),
        )
        .unwrap();
    let tampered = original.replace("PROPOSAL-CONTENT-MARKER", "TAMPERED-CONTENT-MARKER");
    assert_ne!(tampered, original);
    db.execute(
        "UPDATE workspace_proposals SET document=?1 WHERE id=?2",
        rusqlite::params![tampered, id],
    )
    .unwrap();
    let refused = reviewer(&f, &["codex", "--subject", &subject, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-proposal-tampered"]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("digest"));
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
    let mut legacy: Value = serde_json::from_str(&original).unwrap();
    let thread = legacy.as_object_mut().unwrap().remove("thread").unwrap();
    legacy["task"] = thread;
    db.execute(
        "UPDATE workspace_proposals SET document=?1 WHERE id=?2",
        rusqlite::params![serde_json::to_string(&legacy).unwrap(), id],
    )
    .unwrap();
    let accepted = reviewer(&f, &["codex", "--subject", &subject, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-proposal-legacy"]);
    assert!(accepted.status.success(), "{}", String::from_utf8_lossy(&accepted.stderr));
    assert_eq!(success_json(&accepted)["status"], "succeeded");
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 2);
}

#[test]
fn a_stale_posting_row_resumes_missing_parts_without_spawning_or_keeping_old_reason() {
    let f = fixture();
    let mut big = String::new();
    for i in 0..30000 { big.push_str(if i % 3 == 0 { "가나다" } else { "abc " }); }
    std::fs::write(f.root.join("fake-result"), &big).unwrap();
    let commit = format!("commit:{}", f.head);
    let out = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-resume-1"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let run = success_json(&out);
    let parts = run["result_parts"].as_u64().unwrap();
    assert!(parts >= 2);
    let db = rusqlite::Connection::open(f.w.store.join("worker-reviewers.sqlite")).unwrap();
    db.execute("UPDATE runs SET status='posting', posted=1, reason='이전 게시 실패', deadline=0 WHERE id='reviewer-resume-1'", []).unwrap();
    let again = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-resume-1"]);
    assert!(again.status.success(), "{}", String::from_utf8_lossy(&again.stderr));
    let resumed = success_json(&again);
    assert_eq!(resumed["status"], "succeeded");
    assert_eq!(resumed["receipt"], "reviewer-resume-1");
    assert_eq!(resumed["reason"], Value::Null);
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
    let view = f.w.show();
    let row = view["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == "reviewer-resume-1").unwrap();
    assert_eq!(row["status"], "succeeded");
    assert_eq!(row["verified"], true);
    assert_eq!(row["reason"], Value::Null);
    let mut rebuilt = String::new();
    for i in 1..=parts {
        let key = if i == 1 { "reviewer-resume-1".to_owned() } else { format!("reviewer-resume-1-p{i}") };
        let body = view["comments"].as_array().unwrap().iter().find(|c| c["id"] == key).unwrap()["body"].as_str().unwrap();
        if i == 1 { rebuilt.push_str(body.split_once("\n\n").unwrap().1); }
        else { rebuilt.push_str(body.split_once('\n').unwrap().1); }
    }
    assert_eq!(rebuilt, big);
}

#[test]
fn succeeded_id_replay_refuses_when_the_receipt_comment_is_gone() {
    let f = fixture();
    let commit = format!("commit:{}", f.head);
    let out = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-replay-guard"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let db = rusqlite::Connection::open(f.w.store.join("journal.sqlite3")).unwrap();
    db.execute("DELETE FROM workspace_comments WHERE id='reviewer-replay-guard'", []).unwrap();
    let again = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-replay-guard"]);
    assert!(!again.status.success());
    let out = success_json(&again);
    assert_eq!(out["status"], "failed");
    assert_eq!(out["receipt"], Value::Null);
    assert!(out["reason"].as_str().unwrap().contains("기본 검토 댓글"));
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
    let view = f.w.show();
    let row = view["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == "reviewer-replay-guard").unwrap();
    assert_eq!(row["status"], "failed");
    assert_eq!(row["verified"], false);
    let third = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-replay-guard"]);
    assert!(!third.status.success());
    let out = success_json(&third);
    assert_eq!(out["status"], "failed");
    assert_eq!(out["receipt"], Value::Null);
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
    let view = f.w.show();
    let row = view["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == "reviewer-replay-guard").unwrap();
    assert_eq!(row["status"], "failed");
    assert_eq!(row["verified"], false);
}

#[test]
fn a_tampered_receipt_body_is_unverified_on_the_board_and_refused_on_replay() {
    let f = fixture();
    let commit = format!("commit:{}", f.head);
    let out = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-body-tamper"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let db = rusqlite::Connection::open(f.w.store.join("journal.sqlite3")).unwrap();
    db.execute("UPDATE workspace_comments SET body = replace(body, 'fake result', 'tampered result') WHERE id='reviewer-body-tamper'", []).unwrap();
    let view = f.w.show();
    let row = view["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == "reviewer-body-tamper").unwrap();
    assert_eq!(row["status"], "failed");
    assert_eq!(row["verified"], false);
    assert!(row["reason"].as_str().unwrap().contains("찾을 수 없거나 내용이 다름"));
    let again = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-body-tamper"]);
    assert!(!again.status.success());
    let out = success_json(&again);
    assert_eq!(out["status"], "failed");
    assert_eq!(out["receipt"], Value::Null);
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
    let db = rusqlite::Connection::open(f.w.store.join("worker-reviewers.sqlite")).unwrap();
    let status: String = db.query_row("SELECT status FROM runs WHERE id='reviewer-body-tamper'", [], |r| r.get(0)).unwrap();
    assert_eq!(status, "failed", "tampered replay must persist failed for /usage");
    let view = f.w.show();
    let row = view["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == "reviewer-body-tamper").unwrap();
    assert_eq!(row["status"], "failed");
    assert_eq!(row["verified"], false);
    let third = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-body-tamper"]);
    assert!(!third.status.success());
    let out = success_json(&third);
    assert_eq!(out["status"], "failed");
    assert_eq!(out["receipt"], Value::Null);
}

#[test]
fn a_tampered_stored_result_is_not_resumed_or_shown_verified() {
    let f = fixture();
    let commit = format!("commit:{}", f.head);
    let _ = f.w.apply("reviewer-result-tamper", "worker-a", json!({"operation":"comment","thread":"ws-request-task","body":"occupied receipt"}));
    let out = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-result-tamper"]);
    assert!(!out.status.success());
    let run = success_json(&out);
    assert_eq!(run["status"], "failed");
    assert_eq!(run["receipt"], Value::Null);
    let db = rusqlite::Connection::open(f.w.store.join("worker-reviewers.sqlite")).unwrap();
    db.execute(
        "UPDATE runs SET result=replace(result, 'fake result', 'tampered result') WHERE id='reviewer-result-tamper'",
        [],
    )
    .unwrap();
    let view = f.w.show();
    let row = view["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == "reviewer-result-tamper").unwrap();
    assert_eq!(row["status"], "failed");
    assert_eq!(row["verified"], false);
    assert!(row["reason"].as_str().unwrap().contains("찾을 수 없거나 내용이 다름"));
    let again = reviewer(&f, &["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-result-tamper"]);
    assert!(!again.status.success());
    let failed = success_json(&again);
    assert_eq!(failed["status"], "failed");
    assert_eq!(failed["verified"], false);
    assert_eq!(failed["receipt"], Value::Null);
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
    let stored: Option<String> = db
        .query_row(
            "SELECT result FROM runs WHERE id='reviewer-result-tamper'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(stored.is_none(), "tampered result must be cleared from the ledger");
    let view = f.w.show();
    let row = view["reviewers"].as_array().unwrap().iter().find(|r| r["id"] == "reviewer-result-tamper").unwrap();
    assert_eq!(row["status"], "failed");
    assert_eq!(row["verified"], false);
    assert!(view["comments"].as_array().unwrap().iter().all(|c| !c["body"].as_str().unwrap_or("").contains("tampered result")));
}

#[test]
fn two_overlapping_calls_with_one_id_start_the_reviewer_once() {
    let f = fixture();
    std::fs::write(f.root.join("fake-mode"), "slow").unwrap();
    let commit = format!("commit:{}", f.head);
    let args = ["codex", "--subject", &commit, "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-overlap"];
    let outs: Vec<std::process::Output> = std::thread::scope(|scope| {
        let calls: Vec<_> = (0..2).map(|_| scope.spawn(|| reviewer(&f, &args))).collect();
        calls.into_iter().map(|call| call.join().unwrap()).collect()
    });
    let runs = std::fs::read_to_string(f.root.join("run-count")).unwrap();
    assert_eq!(runs.lines().count(), 1, "the fake reviewer started more than once: {runs:?}");
    let won: Vec<_> = outs.iter().filter(|out| out.status.success()).collect();
    assert_eq!(won.len(), 1, "exactly one overlapping call owns the run");
    assert_eq!(success_json(won[0])["status"], "succeeded");
    let lost = outs.iter().find(|out| !out.status.success()).unwrap();
    let lost_error = String::from_utf8_lossy(&lost.stderr);
    assert!(lost_error.contains("진행 중"), "the loser must follow the stored in-progress run: {lost_error}");
    let rows = f.w.show()["reviewers"].as_array().unwrap().iter().filter(|r| r["id"] == "reviewer-overlap").count();
    assert_eq!(rows, 1);
    let again = reviewer(&f, &args);
    assert!(again.status.success(), "{}", String::from_utf8_lossy(&again.stderr));
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
}

#[test]
fn a_remote_reviewer_replays_its_success_against_the_endpoint_that_took_the_post() {
    let f = fixture();
    let commit = format!("commit:{}", f.head);
    // The reviewer ledger lives on this peer; the workspace journal lives behind the endpoint.
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    let args = ["codex", "--subject", commit.as_str(), "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-remote-replay"];
    let first = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    assert!(!peer.join("journal.sqlite3").exists(), "the peer must not hold the workspace journal");
    let again = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(again.status.success(), "remote replay must stay a success: {}", String::from_utf8_lossy(&again.stderr));
    let out = success_json(&again);
    assert_eq!(out["status"], "succeeded");
    assert_eq!(out["verified"], true);
    assert_eq!(out["receipt"], "reviewer-remote-replay");
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
    let db = rusqlite::Connection::open(peer.join("worker-reviewers.sqlite")).unwrap();
    let status: String = db.query_row("SELECT status FROM runs WHERE id='reviewer-remote-replay'", [], |r| r.get(0)).unwrap();
    assert_eq!(status, "succeeded");
    // A remote body that really differs is still refused.
    let db = rusqlite::Connection::open(f.w.store.join("journal.sqlite3")).unwrap();
    db.execute("UPDATE workspace_comments SET body = replace(body, 'fake result', 'tampered result') WHERE id='reviewer-remote-replay'", []).unwrap();
    let tampered = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(!tampered.status.success());
    assert_eq!(success_json(&tampered)["status"], "failed");
}

#[test]
fn an_unreadable_endpoint_does_not_turn_a_success_into_a_failure() {
    let f = fixture();
    let commit = format!("commit:{}", f.head);
    let peer = f.root.join("peer-store");
    std::fs::create_dir_all(&peer).unwrap();
    let args = ["codex", "--subject", commit.as_str(), "--tree", f.repo.to_str().unwrap(), "--id", "reviewer-unreadable"];
    let first = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let comments_before = f.w.show()["comments"].as_array().unwrap().len();
    let blind = reviewer_at(&f, &peer, "http://127.0.0.1:1", &args);
    assert!(!blind.status.success(), "an unverified replay must not look like a verified success");
    let stderr = String::from_utf8_lossy(&blind.stderr);
    assert!(stderr.contains("확인하지 못함"), "{stderr}");
    assert!(!stderr.contains("찾을 수 없거나 내용이 다름"), "unreadable is not an integrity finding: {stderr}");
    let out = success_json(&blind);
    assert_eq!(out["status"], "succeeded");
    assert_eq!(out["verified"], false);
    assert_eq!(out["receipt"], Value::Null);
    let db = rusqlite::Connection::open(peer.join("worker-reviewers.sqlite")).unwrap();
    let status: String = db.query_row("SELECT status FROM runs WHERE id='reviewer-unreadable'", [], |r| r.get(0)).unwrap();
    assert_eq!(status, "succeeded", "an unread comment is not evidence of change");
    assert_eq!(f.w.show()["comments"].as_array().unwrap().len(), comments_before, "no integrity comment may be posted");
    let healed = reviewer_at(&f, &peer, &f.w.endpoint, &args);
    assert!(healed.status.success(), "{}", String::from_utf8_lossy(&healed.stderr));
    assert_eq!(success_json(&healed)["verified"], true);
    assert_eq!(std::fs::read_to_string(f.root.join("run-count")).unwrap().lines().count(), 1);
}
