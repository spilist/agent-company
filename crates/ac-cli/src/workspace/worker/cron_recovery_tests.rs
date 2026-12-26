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
    if mode == "start" {
        let _guard = lock().unwrap();
        let owner = owner(ac_agents::worker::TURNS[0].name).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        starting(
            tree,
            claim["token"].as_str().unwrap(),
            &owner,
            None,
            &[],
            Path::new("/dev/null"),
        )
        .unwrap();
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
        let owner = owner_with(ac_agents::worker::TURNS[0].name, &Fixed).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let token = claim["token"].as_str().unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        starting_with(
            tree,
            token,
            &owner,
            (None, &[]),
            Path::new("/dev/null"),
            &Fixed,
        )
        .unwrap();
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
            !recovery.quiet(&stopped("any", "sortie", false)),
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
    if mode == "own-edit" {
        let _guard = lock().unwrap();
        let owner = owner(ac_agents::worker::TURNS[0].name).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let token = claim["token"].as_str().unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        starting(tree, token, &owner, None, &[], Path::new("/dev/null")).unwrap();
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
        let owner = owner(ac_agents::worker::TURNS[0].name).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        starting(
            tree,
            claim["token"].as_str().unwrap(),
            &owner,
            None,
            &[],
            Path::new("/dev/null"),
        )
        .unwrap();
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
        let owner = owner(ac_agents::worker::TURNS[0].name).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        if mode == "starting" {
            starting(
                tree,
                claim["token"].as_str().unwrap(),
                &owner,
                None,
                &[],
                Path::new("/dev/null"),
            )
            .unwrap();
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
    fn tree_busy(&self, _tree: &Path, _since: u64) -> Result<bool> {
        Ok(false)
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
    fn tree_busy(&self, _tree: &Path, _since: u64) -> Result<bool> {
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
        Host.tree_busy(Path::new("/"), 0).unwrap_err(),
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

#[test]
fn a_slot_covers_what_its_turn_may_be_on_and_nothing_once_the_turn_is_gone() {
    let dir = fixture();
    let tree = dir.path().join("repo");
    let write = |name: &str, text: &str| fs::write(dir.path().join(name), text).unwrap();
    let cover = || Cover::read(&json!({"tree": tree}));
    let covers = |task: &str, sortie: &str, fresh| cover().covers(&stopped(task, sortie, fresh));
    let covered = || {
        ["handed", "taken", "newer", "older"].map(|task| {
            let sortie = if task == "newer" { "s-new" } else { "s-old" };
            covers(task, sortie, true)
        })
    };
    write("cron-wake.json", &json!({"phase":"starting"}).to_string());
    assert_eq!(covered(), [true; 4]);
    write(
        "cron-wake.json",
        &json!({"handed":"handed","before":["s-old"]}).to_string(),
    );
    assert_eq!(covered(), [true, false, true, false]);
    assert!(!covers("newer", "s-new", false));
    slots::line(&tree, &["switch", "-q", "-c", "h-newer"]).unwrap();
    assert!(covers("newer", "s-new", false));
    let git = |args: &[&str]| {
        let user = ["-c", "user.name=T", "-c", "user.email=fixture"];
        slots::line(&tree, &[&user[..], args].concat())
    };
    git(&["commit", "-q", "--allow-empty", "-m", "work"]).unwrap();
    git(&[
        "rebase",
        "-q",
        "--force-rebase",
        "--exec",
        "false",
        "HEAD~1",
    ])
    .unwrap_err();
    assert_eq!(git(&["rev-parse", "--abbrev-ref", "HEAD"]).unwrap(), "HEAD");
    assert!(covers("newer", "s-new", false));
    let paused = tree.join(".git/rebase-merge/head-name");
    let earlier = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    let paused = fs::File::options().write(true).open(paused).unwrap();
    paused.set_modified(earlier).unwrap();
    assert!(!covers("newer", "s-new", false));
    git(&["rebase", "--abort"]).unwrap();
    git(&["switch", "-q", "--detach"]).unwrap();
    write("cron-wake.tasks", "-\n-taken\n");
    assert_eq!(covered(), [true, true, false, false]);
    write("cron-wake.tasks", "-\n-taken\n-older\n+older\n");
    assert_eq!(covered(), [true, true, false, false]);
    fs::remove_dir_all(tree.join(".git")).unwrap();
    assert_eq!(covered(), [true; 4]);
}
fn stopped(task: &str, sortie: &str, fresh: bool) -> Stopped {
    Stopped {
        report: None,
        continues: None,
        task: task.to_owned(),
        sortie: sortie.to_owned(),
        handoff: format!("h-{task}"),
        fresh,
        unread: vec![],
    }
}
struct Stray {
    group: bool,
}

impl Observe for Stray {
    fn boot(&self) -> Result<String> {
        Fixed.boot()
    }
    fn start(&self) -> Result<u64> {
        Fixed.start()
    }
    fn group_live(&self, _group: i32) -> Result<bool> {
        Ok(self.group)
    }
    fn tree_busy(&self, _tree: &Path, _since: u64) -> Result<bool> {
        Ok(true)
    }
}

#[test]
fn a_process_left_behind_by_an_ended_turn_holds_the_slot_and_not_the_task() {
    let gone = |group, boot| busy(&Stray { group }, Path::new("/"), boot, 1, Some(7)).unwrap();
    assert_eq!(gone(true, "fixture-boot"), (true, false));
    assert_eq!(gone(false, "fixture-boot"), (true, true));
    assert_eq!(gone(true, "earlier-boot"), (true, true));
    let unrecorded = busy(
        &Stray { group: false },
        Path::new("/"),
        "fixture-boot",
        1,
        None,
    );
    assert_eq!(unrecorded.unwrap(), (true, false));
}
