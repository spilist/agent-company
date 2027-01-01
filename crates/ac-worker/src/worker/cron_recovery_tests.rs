use super::*;
use std::{
    os::unix::process::CommandExt,
    process::{Command, Stdio},
};

fn begin(root: &Path, marked: bool) -> (std::path::PathBuf, String) {
    let owner = owner(ac_agents::worker::TURNS[0].name).unwrap();
    let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
    let tree = std::path::PathBuf::from(claim["tree"].as_str().unwrap());
    let token = claim["token"].as_str().unwrap().to_owned();
    if marked {
        starting(&tree, &token, &owner, None, &[], Path::new("/dev/null")).unwrap();
    }
    (tree, token)
}

fn sleeper(seconds: &str) -> std::process::Child {
    Command::new("sleep")
        .arg(seconds)
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .unwrap()
}

const UNKNOWN: [&str; 5] = [
    "unobservable",
    "unobservable-tree",
    "corrupt",
    "inconsistent",
    "impossible-group",
];

#[test]
fn subprocess_helper() {
    let Ok(mode) = std::env::var("AC_CRON_RECOVERY_TEST") else {
        return;
    };
    let root = std::path::PathBuf::from(std::env::var_os("AC_CRON_TEST_ROOT").unwrap());
    let _guard = lock().unwrap();
    println!("entered {mode}");
    if mode == "start" {
        let (tree, _) = begin(&root, true);
        let child = sleeper("3");
        spawned(&tree, child.id()).unwrap();
        std::process::exit(0);
    }
    if UNKNOWN.contains(&mode.as_str()) {
        let unobservable = Unobservable {
            tree_only: mode == "unobservable-tree",
        };
        let observer: &dyn Observe = if mode.starts_with("unobservable") {
            &unobservable
        } else {
            &Fixed
        };
        let owner = owner_with(ac_agents::worker::TURNS[0].name, &Fixed).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let token = claim["token"].as_str().unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        starting(tree, token, &owner, None, &[], Path::new("/dev/null")).unwrap();
        let mut child = sleeper("60");
        spawned(tree, child.id()).unwrap();
        let marker = wake_files::marker(tree).unwrap();
        let group = wake_files::group_file(tree).unwrap();
        let written = fs::read(&marker).unwrap();
        let recorded = fs::read(&group).unwrap();
        if mode == "corrupt" {
            fs::write(&marker, "{").unwrap();
        }
        if mode == "impossible-group" {
            fs::write(&group, "-1").unwrap();
        }
        if mode == "inconsistent" {
            let mut record: Value = serde_json::from_slice(&written).unwrap();
            record["boot"] = json!("other-boot");
            fs::write(&marker, record.to_string()).unwrap();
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
        let kept = (marker.exists(), group.exists());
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
            !recovery.quiet(&stopped("any", "sortie"), &json!("cron")),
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
        fs::write(&marker, written).unwrap();
        fs::write(&group, recorded).unwrap();
        let observed = recover_with(&Fixed).unwrap();
        assert_eq!(observed.released, [token], "{:?}", observed.held);
        assert!(slots::list().unwrap()["slots"][0]["owner"].is_null());
        return;
    }
    if mode == "live-group" {
        let held = recover().unwrap().held;
        assert_eq!(held.len(), 1, "{held:?}");
        assert_held();
        return;
    }
    if mode == "dirty" {
        let (tree, token) = begin(&root, true);
        let marker = wake_files::marker(&tree).unwrap();
        let mut record: Value = serde_json::from_slice(&fs::read(&marker).unwrap()).unwrap();
        record["handed"] = "ws-a..b-task".into();
        wake_files::replace(&marker, &record).unwrap();
        spawned(&tree, i32::MAX as u32).unwrap();
        fs::write(tree.join("uncommitted"), "staged").unwrap();
        slots::line(&tree, &["add", "uncommitted"]).unwrap();
        fs::write(tree.join("uncommitted"), "keep me").unwrap();
        fs::write(tree.join("untracked"), "new file").unwrap();
        fs::create_dir_all(tree.join(".worker")).unwrap();
        fs::write(tree.join(".worker/secret"), "not work").unwrap();
        let Disposition::Released {
            saved: Some(branch),
        } = settle(&token).unwrap()
        else {
            panic!("a slot with the turn's own edit was not preserved and released");
        };
        assert!(branch.starts_with("saved/"), "{branch}");
        let kept = slots::line(&tree, &["show", &format!("{branch}:uncommitted")]).unwrap();
        assert_eq!(kept, "keep me");
        assert_eq!(
            slots::line(&tree, &["show", &format!("{branch}^:uncommitted")]).unwrap(),
            "staged"
        );
        let added = slots::line(&tree, &["show", &format!("{branch}:untracked")]).unwrap();
        assert_eq!(added, "new file");
        assert!(
            slots::line(
                &tree,
                &["cat-file", "-e", &format!("{branch}:.worker/secret")]
            )
            .is_err()
        );
        assert!(
            slots::line(&tree, &["branch", "-r", "--contains", &branch])
                .unwrap()
                .is_empty()
        );
        assert!(slots::list().unwrap()["slots"][0]["owner"].is_null());
        assert!(recover().unwrap().released.is_empty());
        let (tree, token) = begin(&root, true);
        spawned(&tree, i32::MAX as u32).unwrap();
        fs::write(tree.join("uncommitted"), "keep me").unwrap();
        let git_dir = slots::line(&tree, &["rev-parse", "--absolute-git-dir"]).unwrap();
        let lock = Path::new(&git_dir).join("index.lock");
        fs::write(&lock, "").unwrap();
        assert!(matches!(settle(&token).unwrap(), Disposition::Kept(_)));
        assert_held();
        assert!(tree.join("uncommitted").exists());
        fs::remove_file(lock).unwrap();
        assert!(matches!(
            settle(&token).unwrap(),
            Disposition::Released { saved: Some(_) }
        ));
        assert!(slots::list().unwrap()["slots"][0]["owner"].is_null());
        let (tree, token) = begin(&root, true);
        spawned(&tree, i32::MAX as u32).unwrap();
        crate::test_child::repository(&tree);
        let nested = tree.join("repo");
        let head = || slots::line(&nested, &["rev-parse", "HEAD"]).unwrap();
        let saved = head();
        for _ in 0..2 {
            assert!(matches!(settle(&token).unwrap(), Disposition::Kept(_)));
            assert_eq!(head(), saved);
            assert_held();
        }
        return;
    }
    if mode != "recover" {
        assert!(matches!(mode.as_str(), "starting" | "unmarked"));
        begin(&root, mode == "starting");
    }
    assert_eq!(recover().unwrap().released.len(), 1);
    assert!(slots::list().unwrap()["slots"][0]["owner"].is_null());
}

fn assert_held() {
    let list = slots::list().unwrap();
    let owner = list["slots"][0]["owner"].as_str().unwrap();
    assert!(owner.starts_with("cron2-"), "{list}");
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
    for mode in UNKNOWN {
        helper(fixture().path(), mode);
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
fn a_surviving_child_holds_the_slot_until_exit_and_dirty_work_is_saved_before_release() {
    let dir = fixture();
    let run = |mode| helper(dir.path(), mode);
    run("start");
    run("live-group");
    std::thread::sleep(std::time::Duration::from_secs(4));
    for mode in ["recover", "starting", "unmarked", "dirty"] {
        run(mode);
    }
}

fn helper(root: &Path, mode: &str) {
    let name = concat!(module_path!(), "::subprocess_helper");
    let result = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name.split_once("::").unwrap().1, "--nocapture"])
        .env("AC_CRON_RECOVERY_TEST", mode)
        .env("AC_CRON_TEST_ROOT", root)
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&result.stdout);
    assert!(
        result.status.success() && said.contains(&format!("entered {mode}")),
        "{mode}: {result:?}"
    );
}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    crate::test_child::repository(dir.path());
    dir
}

#[test]
fn only_current_sorties_and_uncertain_new_arrivals_are_covered() {
    let actor = json!("cron");
    let owner = "cron2-fixture:1:claude";
    let prefix = wake_files::prefix(owner);
    let taken = format!("ws-{prefix}take");
    let older = format!("ws-{prefix}old");
    let cover = Cover::read(&json!({"owner":owner, "handed":"handed",
        "sortie":"s-handed","actor":actor,"before":["s-handed",older]}));
    assert!(cover.covers(&stopped("handed", "s-handed"), &actor));
    assert!(cover.covers(&stopped("taken", &taken), &actor));
    assert!(!cover.covers(&stopped("handed", "replaced"), &actor));
    assert!(!cover.covers(&stopped("other", "s-other"), &actor));
    let mut recent = stopped("lost", "ws-unprefixed");
    recent.fresh = true;
    assert!(cover.covers(&recent, &actor));
    assert!(!cover.covers(&recent, &json!("another")));
    recent.fresh = false;
    assert!(!cover.covers(&recent, &actor));
    recent.fresh = true;
    recent.sortie = format!("ws-{}take", wake_files::prefix("different"));
    assert!(!cover.covers(&recent, &actor), "another identified turn");
    recent.sortie = older;
    assert!(!cover.covers(&recent, &actor), "present at launch");

    let board = |current: &str| {
        json!({
            "journal":{"tasks":[{"id":"handed","current_sortie":current}]},
            "selection":[{"task":"handed","phase":"waiting","candidate":true},
                         {"task":"new","phase":"ready","candidate":true}]
        })
    };
    let mut recovery = Recovery {
        covers: vec![cover],
        ..Recovery::default()
    };
    let candidate =
        |r: &Recovery, current| r.free(&board(current))["selection"][0]["candidate"] == true;
    assert!(!candidate(&recovery, "s-handed"));
    assert!(!candidate(&recovery, &taken));
    assert!(candidate(&recovery, "replaced"));
    for record in [json!({"owner":owner,"phase":"starting"}), Value::Null] {
        let old = Cover::read(&record);
        assert!(old.covers(&stopped("other", "s-other"), &actor));
        recovery.covers = vec![old];
        assert!(!candidate(&recovery, "replaced"));
        assert_eq!(
            recovery.free(&board("replaced"))["selection"][1]["candidate"],
            true
        );
    }
}

fn stopped(task: &str, sortie: &str) -> Stopped {
    Stopped {
        unread: Vec::new(),
        report: Some(Value::Null),
        continues: None,
        task: task.to_owned(),
        sortie: sortie.to_owned(),
        handoff: format!("h-{task}"),
        fresh: false,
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
    #[cfg(target_os = "linux")]
    {
        use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
        let spawn = |group| {
            let mut sleep = Command::new("sleep");
            sleep.arg("60").process_group(group).spawn().unwrap()
        };
        let mut leader = spawn(0);
        let group = i32::try_from(leader.id()).unwrap();
        let mut left = spawn(group);
        let die = |child: &mut std::process::Child| {
            child.kill().unwrap();
            let unreaped = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
            waitid(WaitId::Pid(Pid::from_child(child)), unreaped).unwrap();
        };
        let live = || Host.group_live(group).unwrap();
        let running = live();
        die(&mut leader);
        let unreaped_leader = live();
        leader.wait().unwrap();
        let reaped_leader = live();
        die(&mut left);
        let only_unreaped = live();
        left.wait().unwrap();
        assert_eq!(
            [
                running,
                unreaped_leader,
                reaped_leader,
                only_unreaped,
                live()
            ],
            [true, true, true, false, false]
        );
    }
}
