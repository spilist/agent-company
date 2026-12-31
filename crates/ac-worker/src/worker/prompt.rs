use super::view::named;
use serde_json::{Value, json};

pub fn handoff_branch(actor: &str, task: &str) -> String {
    let name = format!("{actor}@{task}");
    let safe = name.len() <= 200
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-@".contains(&c))
        && !name.contains("..")
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.ends_with(".lock");
    if safe {
        format!("worker/{name}")
    } else {
        format!(
            "worker/ac-handoff-{}",
            &crate::storage::digest(name.as_bytes())[..24]
        )
    }
}

pub fn continue_from(commit: &str) -> String {
    saved_start(commit, None)
}

pub(super) fn saved_start(commit: &str, handoff: Option<&str>) -> String {
    let tip = handoff.map_or_else(String::new, |branch| format!(
        " Prefer a freshly fetched {branch} tip instead only if that successful prune left `origin/{branch}` and `git merge-base --is-ancestor {commit} origin/{branch}` succeeds."
    ));
    format!(
        "Continue from {commit}: use only this task's authorized repository. Verify `git cat-file -t {commit}` returns commit locally and that it is reachable from a local branch or checkpoint in this repository (`git for-each-ref --contains {commit} refs/heads`), fetching from origin if missing. Use the exact saved commit even if absent on origin. Never resume from another repository, a new clone that lacks the checkpoint, or an object left only by a stale remote-tracking ref; a `refs/remotes/origin/...` value is usable only after a successful `git fetch --prune origin` in this repository and proof that the saved commit is still contained.{tip} Check out and verify HEAD before working. If the repository or commit is unavailable, keep one wait naming the repository, ID, result and recovery owner. Start over only when the task says to. Retain unfinished work on a private local branch."
    )
}

/// The lines after the fixed head of a worker prompt, read from the workspace on the controller.
pub(super) fn prompt_tail(view: &Value, task: &str, slug: &str) -> String {
    let mut prompt = String::new();
    if slug == "ac" {
        prompt.push_str("Carry it out with the member skill, .agents/skills/member/SKILL.md in this checkout, which owns the order of the work above here.\n");
        prompt.push_str(match view["seat"]["automatic_queue"].as_bool() {
            Some(true) => "Use the automatic queue handoff in docs/Landing.md for verified public repository work with permission to publish. Keep a clean local worker branch. Only then push the handoff branch your take receipt names with `git push origin HEAD:refs/heads/<handoff>` and report exactly one extra ac:queue evidence row with decision or routine. The queue owns PRs, review and installation. For private, publication-forbidden, manual, unfinished or uncertain work, report instead one ac:outside-queue evidence row whose observation says why. A passing report with a commit and neither row is refused; never publish to clear that. Check result.handoff in the receipt before finishing.\n",
            Some(false) => "For authorized public work, push your own worker branch (the handoff named in your take receipt) to spilist/agent-company, open its PR, and answer its review there. Follow docs/Landing.md and report the PR, Reviewed head, Blocker count and answers. Only main merges and installs.\n",
            None => "The controller's publication route is unknown. Keep the commit local and report with one ac:outside-queue evidence row explaining the missing route. Ask main to confirm the route before publication. Follow an explicit queue handoff direction from main for this task only for authorized public work.\n",
        });
    } else {
        prompt.push_str("Use the handoff branch your take receipt names and report its full commit. Push only verified work authorized for publication after all publication checks pass.\n");
    }
    let known = named(&view["journal"]["tasks"], "id", &json!(task));
    if known.is_some_and(|t| t["continues"].is_string()) {
        prompt.push_str("Only after a successful take, follow result.continues in that receipt before working.\n");
    }
    if let Some(t) = known
        && let Some(a) = t["assessments"]
            .as_array()
            .and_then(|v| v.last().filter(|x| x["verdict"] == json!("reject")))
    {
        // Marker mirrors verdict_delivery from the same stored basis.
        let revisions = t["revisions"].as_array();
        let current = revisions.and_then(|revisions| revisions.last());
        let basis_revision = a["basis"]["revision"].as_u64();
        let older = match (
            revisions.and_then(|revisions| {
                revisions
                    .iter()
                    .find(|revision| revision["revision"].as_u64() == basis_revision)
            }),
            current,
        ) {
            (Some(old), Some(current)) => {
                old["requirements"] != current["requirements"]
                    || old["consumer"] != current["consumer"]
            }
            _ => true,
        };
        let marker = if older {
            " This verdict is for an older revision of the requirements."
        } else {
            ""
        };
        prompt.push_str(&format!(
            "Previous verdict on {task}: reject from {} — {}.{marker} Read it before planning.\n",
            a["report"].as_str().unwrap_or(""),
            a["summary"].as_str().unwrap_or("")
        ));
    }
    prompt
}

#[test]
fn publication_route_comes_only_from_the_controller() {
    let ac = |seat| prompt_tail(&json!({"seat":seat}), "task", "ac");
    for seat in [
        json!({}),
        json!({"automatic_queue":null}),
        json!({"automatic_queue":"false"}),
    ] {
        let prompt = ac(seat);
        assert!(!prompt.contains("open its PR"), "{prompt}");
        assert!(!prompt.contains("git push"));
        assert!(prompt.contains("ac:outside-queue"));
        assert!(prompt.contains("main to confirm"));
    }
    let queued = ac(json!({"automatic_queue":true}));
    assert!(queued.contains("automatic queue handoff"));
    assert!(!queued.contains("open its PR"));
    let manual = ac(json!({"automatic_queue":false}));
    assert!(manual.contains("open its PR"));
    assert!(!manual.contains("automatic queue handoff"));
    let other = json!({"seat":{"automatic_queue":true},
        "journal":{"tasks":[{"id":"task","continues":"c1"}]}});
    let other = prompt_tail(&other, "task", "other");
    assert!(other.contains("result.continues") && !other.contains("c1"));
    assert!(other.contains("handoff branch your take receipt names"));
    assert!(other.contains("only verified work authorized for publication"));
    assert!(!other.contains("ac:queue"));
}

#[test]
fn saved_checkpoint_instructions_require_local_reference_and_fresh_fetch() {
    let manual = continue_from("abc123");
    assert!(manual.contains("authorized repository"));
    assert!(manual.contains("refs/heads"));
    assert!(manual.contains("stale remote-tracking"));
    assert!(manual.contains("git fetch --prune origin"));
    assert!(manual.contains("keep one wait naming the repository"));
    let branch = saved_start("abc123", Some("worker/old@task"));
    assert!(branch.contains("only if that successful prune left `origin/worker/old@task`"));
    assert!(branch.contains("git merge-base --is-ancestor abc123 origin/worker/old@task"));
    assert!(!branch.contains("If origin lacks it"));
}
