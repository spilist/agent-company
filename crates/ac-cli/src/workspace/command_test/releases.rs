use super::{Workspace, success};
use serde_json::{Value, json};
use std::{fs, process::Stdio};

#[test]
fn only_one_authenticated_release_claim_dispatches_and_readback_survives_restart() {
    let mut w = Workspace::new();
    let rejected = |key: &str, actor: &str, command: Value| {
        assert!(
            !w.command(key, actor, command)
                .output()
                .unwrap()
                .status
                .success(),
            "{key}"
        );
    };
    let target = json!({"operation":"release_target","slug":"ac","destination":"preview",
        "host":"fixture-host","executor":"worker-a","settings":{"SITE":false},"expected":null});
    rejected("wrong-owner", "worker-a", target.clone());
    let mut malformed = target.clone();
    malformed["settings"]["SITE"] = json!("value");
    rejected("no-values", "commander", malformed);
    w.apply("initial", "commander", target.clone());
    let oid = "a".repeat(40);
    let mut release = json!({"operation":"release","slug":"ac","destination":"preview","expected":"initial","revision":oid});
    rejected("missing", "commander", release.clone());
    let mut ready = target.clone();
    ready["expected"] = json!("initial");
    ready["settings"]["SITE"] = json!(true);
    w.apply("ready", "commander", ready.clone());
    rejected("stale", "commander", release.clone());
    release["expected"] = json!("ready");
    let queued = w.apply("requested", "commander", release.clone());
    assert_eq!(queued, w.apply("requested", "commander", release.clone()));
    let claim = json!({"operation":"release_claim","slug":"ac","destination":"preview",
        "host":"fixture-host","release":"requested","verified_revision":oid});
    rejected("other", "worker-b", claim.clone());
    let mut wrong = claim.clone();
    wrong["host"] = json!("elsewhere");
    rejected("wrong-host", "worker-a", wrong);
    let mut wrong = claim.clone();
    wrong["verified_revision"] = json!("b".repeat(40));
    rejected("wrong-revision", "worker-a", wrong);
    let mut second = w.command("claim", "worker-a", claim.clone());
    let first = w
        .command("claim", "worker-a", claim.clone())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let second = success(second.output().unwrap());
    let receipts = [success(first.wait_with_output().unwrap()), second];
    // Disposable deployment target. Lose the response after the write, before observation.
    let path = w.directory.path().join("preview");
    for receipt in receipts {
        if receipt["dispatch"] == true {
            let mut file = fs::File::create_new(&path).unwrap();
            std::io::Write::write_all(&mut file, oid.as_bytes()).unwrap();
        }
    }
    rejected("duplicate", "worker-a", claim.clone());
    ready["expected"] = json!("claim");
    rejected("retarget", "commander", ready);
    release["expected"] = json!("claim");
    rejected("repeat", "commander", release.clone());
    w.stop();
    w.start();
    assert_eq!(
        w.show()["repositories"][0]["release_targets"]["preview"]["status"],
        "uncertain"
    );
    assert!(w.apply("claim", "worker-a", claim)["dispatch"].is_null());
    let mut read = json!({"operation":"release_observation","slug":"ac","destination":"preview","host":"fixture-host",
        "claim":"claim","observed":fs::read_to_string(path).unwrap()});
    assert_eq!(
        w.apply("seen", "worker-a", read.clone())["result"]["target"]["status"],
        "confirmed"
    );
    release["expected"] = json!("seen");
    release["revision"] = json!("b".repeat(40));
    w.apply("again", "commander", release);
    w.apply("next","worker-a",json!({"operation":"release_claim","slug":"ac","destination":"preview","host":"fixture-host","release":"again","verified_revision":"b".repeat(40)}));
    let stale = w.command("old", "worker-a", read.clone()).output().unwrap();
    assert!(!stale.status.success());
    read["claim"] = json!("next");
    assert_eq!(
        w.apply("different", "worker-a", read)["result"]["target"]["status"],
        "different"
    );
}

#[test]
fn lost_first_claim_before_dispatch_requires_absence_and_a_fresh_request() {
    use std::os::{fd::OwnedFd, unix::net::UnixStream};

    let mut w = Workspace::new();
    let target = w.directory.path().join("unwritten");
    w.apply(
        "ready",
        "commander",
        json!({"operation":"release_target","slug":"ac","destination":"preview",
        "host":"fixture-host","executor":"worker-a","settings":{},"expected":null}),
    );
    let oid = "a".repeat(40);
    let mut release = json!({"operation":"release","slug":"ac","destination":"preview","expected":"ready","revision":oid});
    let original = w.apply("first", "commander", release.clone());
    let mut claim = json!({"operation":"release_claim","slug":"ac","destination":"preview",
        "host":"fixture-host","release":"first","verified_revision":oid});

    // The CLI receives a committed claim but cannot deliver it to its caller.
    let (writer, reader) = UnixStream::pair().unwrap();
    drop(reader);
    let lost = w
        .command("claim", "worker-a", claim.clone())
        .stdout(Stdio::from(OwnedFd::from(writer)))
        .output()
        .unwrap();
    assert!(!lost.status.success());
    assert!(String::from_utf8_lossy(&lost.stderr).contains("Receipt delivery failed"));
    w.stop();
    w.start();
    let replay = w.apply("claim", "worker-a", claim.clone());
    assert!(replay.get("dispatch").is_none());
    assert_eq!(replay["result"]["target"]["status"], "uncertain");
    let refused = |key: &str, actor: &str, cmd: &Value| {
        assert!(
            !w.command(key, actor, cmd.clone())
                .output()
                .unwrap()
                .status
                .success()
        );
    };
    let mut retry = release.clone();
    retry["expected"] = json!("claim");
    refused("early", "commander", &retry);
    refused("again", "worker-a", &claim);
    let mut read = json!({"operation":"release_observation","slug":"ac","destination":"preview",
        "host":"fixture-host","claim":"claim","observed":"unknown"});
    refused("unknown", "worker-a", &read);
    assert_eq!(
        fs::metadata(target).unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
    read["observed"] = json!("absent");
    let observed = w.apply("checked", "worker-a", read);
    assert_eq!(observed["result"]["target"]["status"], "different");
    assert_eq!(observed["result"]["target"]["observed"], "absent");
    assert!(
        w.apply("claim", "worker-a", claim.clone())
            .get("dispatch")
            .is_none()
    );
    assert_eq!(original, w.apply("first", "commander", release.clone()));
    refused("stale-claim", "worker-a", &claim);
    refused("stale-release", "commander", &release);
    release["expected"] = json!("checked");
    refused("first", "commander", &release);
    w.apply("fresh", "commander", release);
    claim["release"] = json!("fresh");
    assert_eq!(w.apply("fresh-claim", "worker-a", claim)["dispatch"], true);
}

#[test]
fn vault_projects_only_names_and_retains_requirements_on_refresh() {
    use std::{io::Write, process::Command};
    let w = Workspace::new();
    let vault = |op: &str, args: &[&str], input: &[u8]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
            .env("HOME", w.directory.path())
            .args(["vault", op, "ac", "preview"])
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        let output = child.wait_with_output().unwrap();
        for bytes in [&output.stdout, &output.stderr] {
            assert!(!String::from_utf8_lossy(bytes).contains("fictional-value"));
        }
        output
    };
    success(vault(
        "import",
        &[],
        b"SITE=fictional-value\nREQUIRED=fictional-value\n",
    ));
    let create = success(vault(
        "project",
        &["first", "fixture-host", "worker-a"],
        b"",
    ));
    assert_eq!(
        create["command"]["settings"],
        json!({"SITE":true,"REQUIRED":true})
    );
    let apply = |v: &Value| {
        w.apply(
            v["key"].as_str().unwrap(),
            "commander",
            v["command"].clone(),
        )
    };
    apply(&create);
    let snapshot = serde_json::to_vec(&w.show()).unwrap();
    let project = |input: &[u8]| vault("project", &["update", "--from-show"], input);
    w.apply("request","commander",json!({"operation":"release","slug":"ac","destination":"preview","expected":"first","revision":"b".repeat(40)}));
    assert!(
        !project(&serde_json::to_vec(&w.show()).unwrap())
            .status
            .success()
    );
    let mut withdraw = create["command"].clone();
    withdraw["expected"] = json!("request");
    w.apply("withdrawn", "commander", withdraw);
    success(vault("import", &[], b"SITE=\nADDED=fictional-value\n"));
    let stale = success(project(&snapshot));
    assert!(
        !w.command("update", "commander", stale["command"].clone())
            .output()
            .unwrap()
            .status
            .success()
    );
    let mut show = w.show();
    let snapshot = serde_json::to_vec(&show).unwrap();
    let first = project(&snapshot);
    show["padding"] = Value::String("x".repeat(17 << 20));
    let mut pretty = serde_json::to_vec_pretty(&show).unwrap();
    pretty.push(b'\n');
    let retry = project(&pretty);
    assert_eq!(first.stdout, retry.stdout);
    let update = success(first);
    assert_eq!(success(retry), update);
    assert_eq!(update["command"]["expected"], "withdrawn");
    for field in ["slug", "destination", "host", "executor"] {
        assert_eq!(update["command"][field], create["command"][field]);
    }
    for invalid in [
        &snapshot[..snapshot.len() - 1],
        &[&snapshot[..], b"{}"].concat(),
    ] {
        let output = project(invalid);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).contains("Invalid workspace snapshot"));
    }
    assert_eq!(
        update["command"]["settings"],
        json!({"SITE":false,"REQUIRED":false,"ADDED":true})
    );
    assert_eq!(apply(&update), apply(&update));
    let view = w.show();
    assert_eq!(
        view["repositories"][0]["release_targets"]["preview"]["settings"],
        update["command"]["settings"]
    );
    assert!(!view.to_string().contains("fictional-value"));
}
