use super::super::{
    cron_recovery::{lock, owner, recover, spawned, starting, tasks_file},
    holdings, progress, slots,
};
use super::{in_a_child, repository};
use serde_json::json;
use std::path::Path;

#[test]
fn a_reused_slot_shows_only_its_present_claim() {
    in_a_child(|root| {
        repository(root);
        let _guard = lock().unwrap();
        let cron = owner(ac_agents::worker::TURNS[0].name).unwrap();
        let claim = |owner: &str| {
            let claim = slots::claim(&root.join("repo"), owner, "HEAD").unwrap();
            let field = |name: &str| claim[name].as_str().unwrap().to_owned();
            (std::path::PathBuf::from(field("tree")), field("token"))
        };
        let tasks = || {
            let list = slots::list().unwrap();
            let held = holdings::slot_holders(&list).unwrap();
            held.into_iter().map(|slot| slot.task).collect::<Vec<_>>()
        };
        let begin = |tree: &Path, token: &str, task: &str| {
            let handed = Some(task);
            starting(tree, token, &cron, handed, &[], Path::new("/dev/null")).unwrap();
            spawned(tree, i32::MAX as u32).unwrap();
            std::fs::write(tasks_file(tree).unwrap(), "-noted\n").unwrap();
        };
        let agent = || {
            progress::members("http://127.0.0.1:1", 1).unwrap()[0]
                .agent
                .clone()
        };
        let some = |task: &str| Some(task.to_owned());

        let (tree, token) = claim(&cron);
        begin(&tree, &token, "old");
        assert_eq!(tasks(), [some("noted"), some("old")]);
        assert!(agent().is_some());
        slots::release(&token, true).unwrap();
        let (_, token) = claim("window");
        std::fs::create_dir_all(tree.join(".worker")).unwrap();
        std::fs::write(
            tree.join(".worker/worker.json"),
            json!({"task":"new"}).to_string(),
        )
        .unwrap();
        assert_eq!(tasks(), [some("new")], "only the window's task is held");
        slots::release(&token, true).unwrap();
        let (_, token) = claim(&cron);
        assert_eq!(
            (tasks(), agent()),
            (vec![None], None),
            "the next turn has not begun"
        );
        assert_eq!(
            recover().unwrap().released,
            [token],
            "it ended before it began"
        );

        let (_, token) = claim(&cron);
        begin(&tree, &token, "old");
        slots::release(&token, true).unwrap();
        let (_, token) = claim(&cron);
        begin(&tree, &token, "next");
        assert_eq!(tasks(), [some("next"), some("noted")]);
        assert_eq!(recover().unwrap().released, [token]);
    });
}
