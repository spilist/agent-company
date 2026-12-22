use super::*;
#[test]
fn queue_pass_context_reaches_peer_without_controller_environment() {
    for automatic in [false, true] {
        let mut w = controller(&["fixture"], &[]);
        if automatic {
            w.stop();
            for file in ["builtin-landing", "serial-queue"] {
                fs::write(w.directory.path().join(file), "").unwrap();
            }
            w.start();
        }
        let peer = Peer::new(&w);
        peer.stand.set(vec![pane(
            "%5",
            "shell",
            "",
            "running",
            json!({"pid":78,"started":7,"cwd":peer.slot()}),
        )]);
        switch(&w, "on", true, &[], 0);
        let started = peer.step(&w)["reserve"].clone();
        assert!(started["name"].is_string(), "no peer worker");
        let control = peer.slot().join("tree/.worker/.ac");
        let record: Value =
            serde_json::from_slice(&fs::read(control.join("worker.json")).unwrap()).unwrap();
        let prompt = fs::read_to_string(control.join("prompt.txt")).unwrap();
        assert_eq!(prompt.contains("ac:outside-queue"), automatic);
        assert_eq!(prompt.contains("ac:queue evidence row"), automatic);
        assert_eq!(record["task"], TASK);
    }
}
