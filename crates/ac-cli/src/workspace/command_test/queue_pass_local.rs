use super::*;

#[test]
fn queue_pass_context_reaches_real_local_start() {
    for automatic in [false, true] {
        let (mut w, stand, root) = fixture();
        if automatic {
            w.stop();
            for marker in ["builtin-landing", "serial-queue"] {
                std::fs::write(root.join(marker), "").unwrap();
            }
            w.start();
        }
        project(&root, "Public fixture");
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("codex"), AGENT).unwrap();
        std::fs::set_permissions(bin.join("codex"), PermissionsExt::from_mode(0o755)).unwrap();
        w.apply("request","commander",json!({"operation":"open","title":"Example","body":"Check","requirements":"Verified result","consumer":"commander"}));
        register_starter(&w);
        let slot = root.join("slots/1");
        stand.set(vec![pane(
            "%5",
            "shell",
            "",
            "running",
            json!({"session_id":null,"pid":77,"started":5,"cwd":slot}),
        )]);
        let mut start = begin(&w, "worker", "codex", "%1");
        if !automatic {
            start
                .env("AC_LANDING_MANAGED_INSTALL", "1")
                .env("AC_LANDING_PROVIDER", "builtin:github")
                .env("AC_LANDING_GITHUB_REPO", "spilist/agent-company")
                .env("AC_LANDING_GITHUB_SLUG", "ac");
        }
        let output = start.output().unwrap();
        assert!(
            output.status.success(),
            "start failed {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let control = slot.join("tree/.worker/.ac");
        let record: Value =
            serde_json::from_slice(&std::fs::read(control.join("worker.json")).unwrap()).unwrap();
        let prompt = std::fs::read_to_string(control.join("prompt.txt")).unwrap();
        assert_eq!(prompt.contains("ac:outside-queue"), automatic);
        assert_eq!(prompt.contains("ac:queue evidence row"), automatic);
        assert_eq!(record["task"], TASK);
    }
}
