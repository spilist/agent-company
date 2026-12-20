use super::*;

pub(crate) fn start_agy(root: &Path, name: &str) -> (std::process::Child, Value) {
    let tree = root.join("slots/1/tree");
    let files = tree.join(".worker/.ac");
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "enter", name])
        .env("AC_SLOTS", root.join("slots"))
        .env("HOME", root.join("wrong"))
        .env("TMUX_PANE", "%5")
        .spawn()
        .unwrap();
    until("ACP session", || {
        assert!(child.try_wait().unwrap().is_none());
        files.join("acp").exists().then_some(())
    });
    let pid = fs::read_to_string(files.join("agent"))
        .unwrap()
        .parse::<u32>()
        .unwrap();
    let live = pane(
        "%5",
        "agy",
        "acp-session",
        "idle",
        json!({"state_approx":true,"pid":pid,"started":6,"cwd":tree}),
    );
    (child, live)
}

pub(crate) fn report_agy(w: &Workspace, name: &str, tree: &Path) {
    let request: Value = until("ACP prompt", || {
        serde_json::from_slice(&fs::read(tree.join(".worker/seen")).ok()?).ok()
    });
    assert_eq!(request["method"], "session/prompt");
    assert_eq!(request["params"]["sessionId"], "acp-session");
    assert_eq!(
        request["params"]["prompt"][0]["text"],
        format!(
            "Read the file {}/.worker/.ac/prompt.txt and do what it says.",
            tree.display()
        )
    );
    w.apply(
        "agy-take",
        name,
        json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}),
    );
    w.apply("agy-report",name,json!({"operation":"report","task":TASK,"expected":w.basis_for(TASK),"sortie":"ws-agy-take","summary":"Completed.","evidence":[{"reference":"fixture","observation":"One turn."}]}));
}

pub(crate) const AGY_CLI: &str = r#"if [ "$1 $2" = "login --status" ]; then
  [ "$AGY_CLI_FORCE_FILE_TOKEN_STORAGE" = "1" ] || exit 8
  printf '%s\n' 'Signed in as account-private (Google OAuth).'
  exit 0
fi
if [ "$*" = "acp --dangerously-skip-permissions" ]; then
  read -r init
  echo '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}'
  read -r new
  echo '{"jsonrpc":"2.0","id":2,"result":{"sessionId":"acp-session"}}'
  read -r turn || exit 1
  case "$turn" in
    *session/set_model*fixture-model*) echo '{"jsonrpc":"2.0","id":3,"result":{}}'; read -r turn || exit 1 ;;
  esac
  echo "$turn" > .worker/seen
  while [ ! -f .worker/.ac/done ]; do [ -d .worker/.ac ] || exit 1; /bin/sleep 0.1; done
  echo '{"jsonrpc":"2.0","id":4,"result":{"stopReason":"end_turn"}}'
  if read -r extra; then exit 1; fi
  exit 0
fi"#;

pub(crate) fn lose_ready(files: &Path) -> std::thread::JoinHandle<()> {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    let socket = files.join("acp");
    let original = files.join("old");
    fs::rename(&socket, &original).unwrap();
    let proxy = UnixListener::bind(&socket).unwrap();
    std::thread::spawn(move || {
        for attempt in 1..=3 {
            let (mut pass, _) = proxy.accept().unwrap();
            let origin = UnixStream::connect(&original).unwrap();
            let mut identity = String::new();
            BufReader::new(origin).read_line(&mut identity).unwrap();
            assert!(!identity.is_empty());
            if attempt == 3 {
                fs::rename(&original, &socket).unwrap();
                pass.shutdown(std::net::Shutdown::Read).unwrap();
            }
            pass.write_all(identity.as_bytes()).unwrap();
        }
    })
}
