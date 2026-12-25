use super::*;

#[test]
fn a_merge_that_main_has_moved_past_is_installed_once_unless_a_newer_build_holds_it() {
    for newer_runs in [false, true] {
        let (mut q, commits) = Queue::start(&["first"]);
        let first = q.publish("first", &commits[0], 7);
        q.judge(&first, "pass");
        q.verify(&first);
        q.wait("merge request", || q.sent().is_some());
        let (merge, tree) = q.merge_of(&first);
        let hand = ["commit-tree", &tree, "-p", &merge, "-m", "By hand"];
        let newer = run(&q.repo, &hand);
        let current = q.w.store.join("runtime/current");
        if newer_runs {
            run(&q.repo, &["merge", "-q", "--ff-only", &newer]);
            fs::create_dir_all(&current).unwrap();
            fs::write(current.join("revision"), &newer).unwrap();
        }
        q.merge_overtaken(&first, Some(&newer));
        q.wait("finished", || {
            !q.repo.join(".git/ac-landing-pending").exists()
        });
        let running = fs::read_to_string(current.join("revision")).unwrap();
        let said = match newer_runs {
            true => format!("Already installed {newer}, which contains {merge}"),
            false => format!("Installed {merge}"),
        };
        assert_eq!(running, if newer_runs { newer } else { merge });
        let receipt = format!("SELECT 1 FROM workspace_comments WHERE instr(body,'{said}')");
        q.wait("receipt", || q.exists(&receipt));
        assert_eq!(q.root.join("launches").exists(), !newer_runs);
    }
}
