use super::*;
use std::{
    os::unix::process::CommandExt,
    process::{Command, Stdio},
};

#[test]
fn subprocess_helper() {
    let Ok(mode) = std::env::var("AC_CRON_RECOVERY_TEST") else {
        return;
    };
    let root = std::path::PathBuf::from(std::env::var_os("AC_CRON_TEST_ROOT").unwrap());
    #[cfg(target_os = "linux")]
    if mode == "mixed" {
        let _guard = lock().unwrap();
        let prior = slots::claim(&root.join("repo"), "prior", "HEAD").unwrap();
        let tree = Path::new(prior["tree"].as_str().unwrap());
        slots::release(prior["token"].as_str().unwrap(), false).unwrap();
        let holder = || {
            let child = Command::new("cat")
                .current_dir(tree)
                .stdin(Stdio::piped())
                .spawn()
                .unwrap();
            let stat = fs::read_to_string(format!("/proc/{}/stat", child.id())).unwrap();
            (
                child,
                super::super::cron_observe::start_ticks(&stat).unwrap(),
            )
        };
        let (mut older, first) = holder();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let (mut newer, start) = holder();
        assert!(first < start);
        let owner = format!("cron2-{}:{start}:codex", Host.boot().unwrap());
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        assert_eq!(Path::new(claim["tree"].as_str().unwrap()), tree);
        let token = claim["token"].as_str().unwrap();
        let recovery = recover().unwrap();
        assert_eq!(
            (recovery.live, recovery.unknown),
            (1, 0),
            "{:?}",
            recovery.held
        );
        assert!(!recovery.quiet());
        assert!(matches!(settle(token).unwrap(), Disposition::Live { .. }));
        newer.wait().unwrap();
        assert!(matches!(settle(token).unwrap(), Disposition::Unrelated(_)));
        older.wait().unwrap();
        assert_eq!(settle(token).unwrap(), Disposition::Released);
        return;
    }
    if mode == "start" {
        let _guard = lock().unwrap();
        let owner = owner(ac_agents::worker::TURNS[0].0).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        starting(tree, claim["token"].as_str().unwrap(), &owner).unwrap();
        let child = Command::new("sleep")
            .arg("3")
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        spawned(tree, child.id()).unwrap();
        std::process::exit(0);
    }
    if [
        "unobservable",
        "unobservable-tree",
        "corrupt",
        "inconsistent",
        "impossible-group",
    ]
    .contains(&mode.as_str())
    {
        let unobservable = Unobservable {
            tree_only: mode == "unobservable-tree",
        };
        let observer: &dyn Observe =
            if mode == "corrupt" || mode == "inconsistent" || mode == "impossible-group" {
                &Fixed
            } else {
                &unobservable
            };
        let _guard = lock().unwrap();
        let owner = owner_with(ac_agents::worker::TURNS[0].0, &Fixed).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let token = claim["token"].as_str().unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        starting_with(tree, token, &owner, &Fixed).unwrap();
        let mut child = Command::new("sleep")
            .arg("60")
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        spawned(tree, child.id()).unwrap();
        let written = fs::read(marker(tree).unwrap()).unwrap();
        let recorded = fs::read(group_file(tree).unwrap()).unwrap();
        if mode == "corrupt" {
            fs::write(marker(tree).unwrap(), "{").unwrap();
        }
        if mode == "impossible-group" {
            fs::write(group_file(tree).unwrap(), "-1").unwrap();
        }
        if mode == "inconsistent" {
            let mut record: Value = serde_json::from_slice(&written).unwrap();
            record["boot"] = json!("other-boot");
            fs::write(marker(tree).unwrap(), record.to_string()).unwrap();
        }
        let recovery = recover_with(observer);
        let settled = settle_with(token, observer);
        let running = child.try_wait().unwrap().is_none();
        let state = Command::new("ps")
            .args(["-o", "stat=", "-p", &child.id().to_string()])
            .output()
            .unwrap();
        let state = String::from_utf8_lossy(&state.stdout).trim().to_owned();
        let listed = slots::list().unwrap();
        let kept = (
            marker(tree).unwrap().exists(),
            group_file(tree).unwrap().exists(),
        );
        child.kill().unwrap();
        child.wait().unwrap();
        let recovery = recovery.unwrap();
        assert!(running, "recovery ended the slot's process group");
        assert!(
            !state.is_empty() && !state.starts_with(['T', 'Z']),
            "recovery stopped the slot's process group: {state:?}"
        );
        assert_eq!(listed["slots"][0]["owner"], owner.as_str(), "{listed}");
        assert_eq!(kept, (true, true), "recovery removed the slot's markers");
        assert!(recovery.released.is_empty(), "{:?}", recovery.released);
        assert_eq!(
            (recovery.live, recovery.unknown, recovery.pending),
            (0, 1, 0)
        );
        assert!(
            !recovery.quiet(),
            "an unknown slot let the wake continue stopped sorties"
        );
        assert_eq!(recovery.held.len(), 1, "{:?}", recovery.held);
        assert_eq!(recovery.held[0]["token"], token);
        assert_eq!(recovery.held[0]["state"], "unknown");
        let reason = recovery.held[0]["reason"].as_str().unwrap();
        assert!(
            reason.contains(match mode.as_str() {
                "corrupt" => "EOF",
                "inconsistent" => "uncertain ownership",
                "impossible-group" => "names no process group",
                _ => "cannot observe",
            }),
            "{reason}"
        );
        assert!(matches!(settled.unwrap(), Disposition::Unknown(_)));
        fs::write(marker(tree).unwrap(), written).unwrap();
        fs::write(group_file(tree).unwrap(), recorded).unwrap();
        let observed = recover_with(&Fixed).unwrap();
        assert_eq!(observed.released, [token], "{:?}", observed.held);
        assert!(slots::list().unwrap()["slots"][0]["owner"].is_null());
        return;
    }
    if mode == "orphan" || mode == "descendant" {
        struct Holder(Option<u64>);
        impl Observe for Holder {
            fn boot(&self) -> Result<String> {
                Fixed.boot()
            }
            fn start(&self) -> Result<u64> {
                Fixed.start()
            }
            fn group_live(&self, _group: i32) -> Result<bool> {
                Ok(false)
            }
            fn tree_newest(&self, _tree: &Path, _since: u64) -> Result<Option<u64>> {
                Ok(self.0)
            }
        }
        let _guard = lock().unwrap();
        let owner = owner_with(ac_agents::worker::TURNS[0].0, &Fixed).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let token = claim["token"].as_str().unwrap().to_owned();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        starting_with(tree, &token, &owner, &Holder(None)).unwrap();
        let record: Value =
            serde_json::from_slice(&fs::read(marker(tree).unwrap()).unwrap()).unwrap();
        let wake_start = record["start"].as_u64().unwrap();
        let older = Holder(Some(wake_start - 1));
        let newer = Holder(Some(wake_start + 1));
        let recovery = recover_with(if mode == "orphan" { &older } else { &newer }).unwrap();
        assert!(recovery.released.is_empty(), "{:?}", recovery.released);
        let listed = slots::list().unwrap();
        assert_eq!(
            listed["slots"][0]["owner"],
            owner.as_str(),
            "the holder's slot stays held"
        );
        assert_eq!(recovery.held.len(), 1, "{:?}", recovery.held);
        if mode == "orphan" {
            assert_eq!((recovery.live, recovery.unknown), (0, 0));
            assert!(
                recovery.quiet(),
                "a dead member behind an older orphan must not block resuming stopped work"
            );
            assert_eq!(recovery.held[0]["state"], "unrelated");
            assert!(matches!(
                settle_with(&token, &older).unwrap(),
                Disposition::Unrelated(_)
            ));
        } else {
            assert_eq!((recovery.live, recovery.unknown), (1, 0));
            assert!(
                !recovery.quiet(),
                "a newer holder is the wake's own descendant and stays live"
            );
        }
        return;
    }
    if mode == "own-edit" {
        let _guard = lock().unwrap();
        let owner = owner(ac_agents::worker::TURNS[0].0).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let token = claim["token"].as_str().unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        starting(tree, token, &owner).unwrap();
        spawned(tree, i32::MAX as u32).unwrap();
        fs::write(tree.join("left-by-the-turn"), "edit").unwrap();
        let Disposition::Kept(reason) = settle(token).unwrap() else {
            panic!("a slot with the turn's own edit was reported released");
        };
        assert!(reason.contains("left-by-the-turn"), "{reason}");
        let listed = slots::list().unwrap();
        assert!(
            listed["slots"][0]["owner"]
                .as_str()
                .unwrap()
                .starts_with("cron2-")
        );
        fs::remove_file(tree.join("left-by-the-turn")).unwrap();
        assert_eq!(settle(token).unwrap(), Disposition::Released);
        assert!(slots::list().unwrap()["slots"][0]["owner"].is_null());
        return;
    }
    if mode == "live-group" {
        let _guard = lock().unwrap();
        let held = recover().unwrap().held;
        assert_eq!(held.len(), 1, "{held:?}");
        assert!(
            slots::list().unwrap()["slots"][0]["owner"]
                .as_str()
                .unwrap()
                .starts_with("cron2-")
        );
        return;
    }
    if mode == "dirty" {
        let _guard = lock().unwrap();
        let owner = owner(ac_agents::worker::TURNS[0].0).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        starting(tree, claim["token"].as_str().unwrap(), &owner).unwrap();
        spawned(tree, i32::MAX as u32).unwrap();
        fs::write(tree.join("uncommitted"), "keep me").unwrap();
        let held = recover().unwrap().held;
        assert_eq!(held.len(), 1, "{held:?}");
        assert!(held[0]["reason"].as_str().unwrap().contains("uncommitted"));
        assert!(tree.join("uncommitted").exists());
        fs::remove_file(tree.join("uncommitted")).unwrap();
        assert_eq!(recover().unwrap().released.len(), 1);
        return;
    }
    if mode == "starting" || mode == "unmarked" {
        let _guard = lock().unwrap();
        let owner = owner(ac_agents::worker::TURNS[0].0).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        if mode == "starting" {
            starting(tree, claim["token"].as_str().unwrap(), &owner).unwrap();
        }
        assert_eq!(recover().unwrap().released.len(), 1);
        assert!(slots::list().unwrap()["slots"][0]["owner"].is_null());
        return;
    }
    if mode == "recover" {
        let _guard = lock().unwrap();
        assert_eq!(recover().unwrap().released.len(), 1);
        assert!(slots::list().unwrap()["slots"][0]["owner"].is_null());
    }
}

struct Fixed;

impl Observe for Fixed {
    fn boot(&self) -> Result<String> {
        Ok("fixture-boot".to_owned())
    }
    fn start(&self) -> Result<u64> {
        Ok(1)
    }
    fn group_live(&self, _group: i32) -> Result<bool> {
        Ok(false)
    }
    fn tree_newest(&self, _tree: &Path, _since: u64) -> Result<Option<u64>> {
        Ok(None)
    }
}

struct Unobservable {
    tree_only: bool,
}

impl Observe for Unobservable {
    fn boot(&self) -> Result<String> {
        if self.tree_only {
            return Fixed.boot();
        }
        Err("fixture host cannot observe processes".into())
    }
    fn start(&self) -> Result<u64> {
        Err("fixture host cannot observe processes".into())
    }
    fn group_live(&self, group: i32) -> Result<bool> {
        if self.tree_only {
            return Fixed.group_live(group);
        }
        Err("fixture host cannot observe processes".into())
    }
    fn tree_newest(&self, _tree: &Path, _since: u64) -> Result<Option<u64>> {
        Err("fixture host cannot observe processes".into())
    }
}

#[test]
fn a_slot_not_proven_idle_stays_held_as_unknown_and_its_group_keeps_running() {
    for mode in [
        "unobservable",
        "unobservable-tree",
        "corrupt",
        "inconsistent",
        "impossible-group",
    ] {
        let dir = fixture();
        let result = helper(dir.path(), mode);
        assert!(
            result.status.success(),
            "{mode}: {}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    }
}

#[cfg(not(target_os = "linux"))]
#[test]
fn this_host_answers_every_process_observation_as_unknown() {
    for error in [
        Host.boot().unwrap_err(),
        Host.start().unwrap_err(),
        Host.group_live(1).unwrap_err(),
        Host.tree_newest(Path::new("/"), 0).unwrap_err(),
    ] {
        assert!(error.to_string().contains("unknown"), "{error}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_surviving_child_keeps_the_slot_until_it_exits_and_a_turns_own_edit_keeps_it_held() {
    exercise("start", "live-group");
}

fn helper(root: &Path, mode: &str) -> std::process::Output {
    Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "workspace::worker::cron_recovery::tests::subprocess_helper",
            "--nocapture",
        ])
        .env("AC_CRON_RECOVERY_TEST", mode)
        .env("AC_CRON_TEST_ROOT", root)
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "1")
        .output()
        .unwrap()
}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    fs::create_dir(&repo).unwrap();
    for args in [
        &["init", "-q"][..],
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=fixture",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "init",
        ][..],
    ] {
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    dir
}

#[cfg(target_os = "linux")]
fn exercise(start_mode: &str, active_mode: &str) {
    let dir = fixture();
    let root = dir.path();
    let helper = |mode: &str| helper(root, mode);
    let start = helper(start_mode);
    assert!(
        start.status.success(),
        "{}",
        String::from_utf8_lossy(&start.stderr)
    );
    let busy = helper(active_mode);
    assert!(
        busy.status.success(),
        "{}",
        String::from_utf8_lossy(&busy.stderr)
    );
    std::thread::sleep(std::time::Duration::from_secs(4));
    let recovered = helper("recover");
    assert!(
        recovered.status.success(),
        "{}{}",
        String::from_utf8_lossy(&recovered.stdout),
        String::from_utf8_lossy(&recovered.stderr)
    );
    let dirty = helper("dirty");
    assert!(
        dirty.status.success(),
        "{}{}",
        String::from_utf8_lossy(&dirty.stdout),
        String::from_utf8_lossy(&dirty.stderr)
    );
    for mode in ["own-edit", "starting", "unmarked"] {
        let result = helper(mode);
        assert!(
            result.status.success(),
            "{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn an_older_orphan_holder_stays_held_but_does_not_block_resuming_stopped_work() {
    for mode in ["orphan", "descendant", "mixed"] {
        let dir = fixture();
        let result = helper(dir.path(), mode);
        assert!(
            result.status.success(),
            "{mode}: {}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    }
}
