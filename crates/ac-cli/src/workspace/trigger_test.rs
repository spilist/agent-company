use super::Workspace;
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt, process::Command};

#[test]
fn a_unit_failure_becomes_one_comment_delivered_to_the_assigned_session() {
    let w = Workspace::new();
    w.open();
    w.apply("reg-trigger","commander",json!({"operation":"register","session":"unit-trigger","engine":"systemd","provider_session":"fixture-host:failed-units","label":"Failed units"}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("unit-trigger")
            .output()
            .unwrap()
            .status
            .success()
    );
    let invocation = w.directory.path().join("invocation");
    // The stand-in lists one failed unit and describes whichever invocation the test names.
    let systemctl = w.directory.path().join("systemctl");
    fs::write(
        &systemctl,
        format!(
            "#!/bin/sh\ncase \" $* \" in\n *' list-units '*) echo 'job.service loaded failed failed A job'; echo 'never.service loaded failed failed Never ran' ;;\n *' never.service '*) printf 'ActiveState=failed\\nInvocationID=\\n' ;;\n *' show '*) printf 'ActiveState=failed\\nResult=exit-code\\nInactiveEnterTimestamp=Mon 2026-12-07 15:21:31 UTC\\nInvocationID=%s\\n' \"$(cat '{}')\" ;;\nesac\n",
            invocation.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&systemctl, fs::Permissions::from_mode(0o755)).unwrap();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    let once = || {
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "trigger", "failed-units"])
            .arg(&w.endpoint)
            .arg(w.credential("unit-trigger"))
            .args([thread.as_str(), "job*", "--once"])
            .env("AC_SYSTEMCTL", &systemctl)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    };
    let events = || {
        let view = w.show();
        let found: Vec<String> = view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["actor"] == "unit-trigger")
            .map(|c| c["body"].as_str().unwrap().to_owned())
            .collect();
        (found, view["delivery"]["pending"].clone())
    };
    fs::write(&invocation, "0123456789abcdef0123456789abcdef").unwrap();
    once();
    once();
    let (found, pending) = events();
    assert_eq!(found.len(), 1, "one failure is one occurrence: {found:?}");
    assert!(found[0].contains("job.service failed (exit-code) at Mon 2026-12-07 15:21:31 UTC"));
    assert!(found[0].contains("not the commander"));
    assert_eq!(pending[0]["session"], "worker-a", "{pending}");
    fs::write(&invocation, "fedcba9876543210fedcba9876543210").unwrap();
    once();
    assert_eq!(events().0.len(), 2, "a new failure is a new occurrence");
    // An occurrence another identity already reported, and a unit that cannot be described, must
    // not hide the failure listed after them.
    let other = "00000000000000000000000000000001";
    w.apply(
        "trigger-failed-unit-00000000000000000000000000000001",
        "worker-b",
        json!({"operation":"comment","thread":thread,"body":"reported by another identity"}),
    );
    fs::write(
        &systemctl,
        format!(
            "#!/bin/sh\ncase \" $* \" in\n *' list-units '*) printf 'a.service x\\nb.service x\\nc.timer x\\nz.service x\\n' ;;\n *' a.service '*) printf 'ActiveState=failed\\nResult=exit-code\\nInactiveEnterTimestamp=T\\nInvocationID={other}\\n' ;;\n *' b.service '*) exit 1 ;;\n *' c.timer '*) printf 'ActiveState=failed\\nResult=resources\\nInactiveEnterTimestamp=n/a\\nInvocationID=00000000000000000000000000000003\\n' ;;\n *' show '*) printf 'ActiveState=failed\\nResult=signal\\nInactiveEnterTimestamp=T\\nInvocationID=00000000000000000000000000000002\\n' ;;\nesac\n"
        ),
    )
    .unwrap();
    once();
    let (found, _) = events();
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found[2].contains("z.service failed (signal)"), "{found:?}");
    let refused = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "trigger", "failed-units"])
        .arg(&w.endpoint)
        .arg(w.credential("unit-trigger"))
        .args([thread.as_str(), "--once"])
        .output()
        .unwrap();
    assert!(
        !refused.status.success(),
        "a trigger without a unit pattern is refused"
    );
}
