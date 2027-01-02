use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use super::http_util::percent_decode;
use super::input::{check_idle, expected_session_refusal, idle_refusal, input_refusal, reported_input, runs_session};
use super::scan::{Session, session_json};
use super::seen::{IdleSettle, stop_fingerprint, sync_seen};
use super::subproc::output_within;
use crate::{procs, tmux};

#[test]
fn only_a_plain_http_address_is_a_board() {
    use super::http_util::board;
    assert_eq!(board(" https://board.example "), Some("https://board.example/".into()));
    assert_eq!(
        board("http://127.0.0.1:8080/agent-company/"),
        Some("http://127.0.0.1:8080/agent-company/".into())
    );
    for refused in [
        "",
        "board.example",
        "javascript:alert(1)",
        "https://",
        "https:///x",
        "https://a.example/?x=1",
        "https://a b",
        "https://board@localhost/",
        "https://board:pw@localhost/",
    ] {
        assert_eq!(board(refused), None, "{refused}");
    }
}

#[test]
fn the_configured_board_reaches_the_page_in_the_peer_list() {
    let cfg = super::Config {
        listen: "127.0.0.1:7377".into(),
        name: "test".into(),
        peers: Vec::new(),
    };
    assert!(super::routes::peers_answer(&cfg, None).get("board").is_none());
    // Only this test reads the variable.
    unsafe { std::env::set_var("OVERLORD_BOARD", "https://board.example/board") };
    let board = super::http_util::configured_board();
    let answer = super::routes::peers_answer(&cfg, board.as_deref());
    assert_eq!(answer["board"], "https://board.example/board/");
    assert_eq!(answer["self"], "test");
}

#[test]
fn the_board_overlord_page_origin_is_allowed_to_embed_from_peers() {
    let cfg = super::Config {
        listen: "127.0.0.1:7378".into(),
        name: "mac".into(),
        peers: Vec::new(),
    };
    let (hosts, origins) = super::build_allowed_sets_with(&cfg, Some("https://terminals.tail.test:8443"));
    assert!(origins.contains("https://terminals.tail.test:8443"));
    assert!(hosts.contains("terminals.tail.test:8443"));
    let (hosts, origins) = super::build_allowed_sets_with(&cfg, Some("https://Terminals.Tail.test:443"));
    assert!(origins.contains("https://terminals.tail.test"));
    assert!(hosts.contains("terminals.tail.test"));
    for refused in [
        "http://terminals.tail.test:7377",
        "https://terminals.tail.test:7377/path",
        "https://user@localhost:7377",
        "https://terminals.tail.test:7377 ",
        "javascript:alert(1)",
        "https://[not-an-ipv6]:7377",
        "https://[::1]:7377",
        "https://localhost:7377",
        "https://127.0.0.1:7377",
        "https://[::ffff:7f00:1]:7377",
        "https://foo.localhost:7377",
        "https://127.1:7377",
        "https://2130706433:7377",
    ] {
        let (hosts, origins) = super::build_allowed_sets_with(&cfg, Some(refused));
        assert_eq!(origins.len(), 3, "{refused}");
        assert_eq!(hosts.len(), 3, "{refused}");
    }
}

#[test]
fn decode() {
    assert_eq!(percent_decode("%2562"), "%62");
    assert_eq!(percent_decode("a+b%"), "a b%");
    assert_eq!(percent_decode("%251&%EC%95%88"), "%1&안");
    assert_eq!(percent_decode("%+5%-1%zz%4"), "% 5%-1%zz%4", "signs are not hex digits");
}

#[test]
fn subprocess_output_is_collected_and_a_hung_child_is_killed() {
    let sh = |script: &str| {
        let mut command = std::process::Command::new("/bin/sh");
        command.args(["-c", script]).stdin(std::process::Stdio::null());
        command
    };
    // More than a pipe buffer on both streams: both must be drained while waiting.
    let out = output_within(
        &mut sh("head -c 200000 /dev/zero; head -c 200000 /dev/zero >&2; exit 3"),
        Duration::from_secs(10),
    )
    .unwrap();
    assert_eq!(
        (out.status.code(), out.stdout.len(), out.stderr.len()),
        (Some(3), 200_000, 200_000)
    );
    let started = Instant::now();
    let error = output_within(&mut sh("exec sleep 30"), Duration::from_millis(100)).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the child was killed, not awaited"
    );
    // The child exits at once but leaves a descendant holding its stdout.
    let started = Instant::now();
    let out = output_within(&mut sh("echo ready; sleep 3 & exit 0"), Duration::from_secs(10)).unwrap();
    assert_eq!(out.stdout, b"ready\n");
    assert!(
        started.elapsed() < Duration::from_millis(2500),
        "an inherited pipe is not awaited"
    );
}

fn test_pane(id: &str) -> tmux::Pane {
    tmux::Pane {
        id: id.into(),
        session: "s".into(),
        session_id: "$1".into(),
        window: "0".into(),
        window_name: "w".into(),
        pane: "0".into(),
        top: 0,
        left: 0,
        pid: 1,
        server_pid: 1,
        path: "/tmp".into(),
        title: String::new(),
        bell: 0,
    }
}

pub(super) fn test_session(pane: &str, agent: Option<procs::Agent>, kind: Option<&'static str>, since: u64) -> Session {
    Session {
        pane: test_pane(pane),
        pid: 1,
        agent,
        ext_agent: None,
        cwd: "/tmp".into(),
        branch: None,
        started: None,
        state: kind.map(|k| crate::file_state::State {
            kind: k,
            since,
            approx: false,
            source: "test",
            session_id: None,
        }),
        latest_request: None,
        latest_response: Some("done".into()),
        activity: None,
        terminal: None,
        task: None,
        pending_questions: 0,
        recent_links: Vec::new(),
        input_clear: None,
        bell: 0,
    }
}

pub(crate) fn observed_task(observation: crate::file_state::Observation) -> serde_json::Value {
    let mut session = test_session("%5", Some(procs::Agent::OpenCode), None, 0);
    session.state = observation.state;
    session.task = observation.task;
    session.terminal = observation.terminal;
    session_json(&session, &HashMap::new(), &HashSet::new())["task"].take()
}

#[test]
fn seen_tracks_stopped_agents_and_resets_on_resume() {
    let mut seen = HashMap::new();
    let shell = test_session("%0", None, None, 0);
    let working = test_session("%1", Some(procs::Agent::Claude), Some("working"), 10);
    let stopped = test_session("%2", Some(procs::Agent::Codex), Some("idle"), 20);
    assert!(stop_fingerprint(&shell).is_none());
    assert!(stop_fingerprint(&working).is_none());
    let fp = stop_fingerprint(&stopped).expect("stopped agent has fingerprint");
    let empty = HashSet::new();
    assert_eq!(session_json(&stopped, &seen, &empty)["unseen"], true);
    seen.insert("%2".into(), fp);
    assert_eq!(session_json(&stopped, &seen, &empty)["unseen"], false);
    // Resuming work clears seen so the next stop is unseen again.
    let resumed = test_session("%2", Some(procs::Agent::Codex), Some("working"), 30);
    assert!(sync_seen(&mut seen, &[resumed]));
    let stopped_again = test_session("%2", Some(procs::Agent::Codex), Some("idle"), 40);
    assert_eq!(session_json(&stopped_again, &seen, &empty)["unseen"], true);
    // Synthetic `codex_title` timestamps must not re-trigger unseen after ack.
    let mut title_a = test_session("%3", Some(procs::Agent::Codex), Some("idle"), 100);
    title_a.state.as_mut().unwrap().source = "codex_title";
    let mut title_b = test_session("%3", Some(procs::Agent::Codex), Some("idle"), 200);
    title_b.state.as_mut().unwrap().source = "codex_title";
    assert_eq!(stop_fingerprint(&title_a), stop_fingerprint(&title_b));
}

#[test]
fn idle_settle_debounces_brief_working_to_idle_flashes() {
    // Idle debounce suppresses the blue dot during brief working -> idle flashes.
    let seen = HashMap::new();
    let mut settle = IdleSettle::default();
    let t0 = Instant::now();
    let w = test_session("%3", Some(procs::Agent::Codex), Some("working"), 50);
    let i = test_session("%3", Some(procs::Agent::Codex), Some("idle"), 60);
    assert!(settle.update(&[w], t0).is_empty());
    let s1 = settle.update(std::slice::from_ref(&i), t0 + Duration::from_millis(100));
    assert!(s1.contains("%3"));
    assert_eq!(session_json(&i, &seen, &s1)["unseen"], false);
    let s2 = settle.update(std::slice::from_ref(&i), t0 + Duration::from_millis(3700));
    assert!(!s2.contains("%3"));
    assert_eq!(session_json(&i, &seen, &s2)["unseen"], true);
}

#[test]
fn bell_bypasses_idle_settle_and_marks_solo_shells_unseen() {
    let mut seen = HashMap::new();
    let mut settle = IdleSettle::default();
    let t0 = Instant::now();

    // Agent rings bell as it finishes -> bypasses 3.5s settle delay immediately.
    let w = test_session("%4", Some(procs::Agent::Claude), Some("working"), 50);
    let mut i = test_session("%4", Some(procs::Agent::Claude), Some("idle"), 60);
    i.bell = 1;
    assert!(settle.update(&[w], t0).is_empty());
    let settling = settle.update(std::slice::from_ref(&i), t0 + Duration::from_millis(100));
    assert!(!settling.contains("%4"));
    assert_eq!(session_json(&i, &seen, &settling)["unseen"], true);

    // Solo shell pane with bell > 0 lights up unseen, clears on ack, and re-triggers on next bell.
    let mut shell = test_session("%5", None, None, 0);
    assert!(stop_fingerprint(&shell).is_none());
    shell.bell = 1;
    let fp1 = stop_fingerprint(&shell).expect("belled shell has fingerprint");
    assert_eq!(session_json(&shell, &seen, &HashSet::new())["unseen"], true);
    seen.insert("%5".into(), fp1);
    assert_eq!(session_json(&shell, &seen, &HashSet::new())["unseen"], false);
    shell.bell = 2;
    assert_eq!(session_json(&shell, &seen, &HashSet::new())["unseen"], true);
}

#[test]
fn a_shell_bell_survives_empty_scan_but_not_pane_recreation() {
    let mut shell = test_session("%0", None, None, 0);
    shell.bell = 1;
    let mut seen = HashMap::from([("%0".into(), stop_fingerprint(&shell).unwrap())]);
    assert!(!sync_seen(&mut seen, &[]));
    assert_eq!(session_json(&shell, &seen, &HashSet::new())["unseen"], false);
    shell.pane.server_pid = 2;
    assert_eq!(session_json(&shell, &seen, &HashSet::new())["unseen"], true);
    shell.pane.server_pid = 1;
    shell.pane.pid = 2;
    assert_eq!(session_json(&shell, &seen, &HashSet::new())["unseen"], true);
}

#[test]
fn seen_identity_distinguishes_deletion_upgrade_incomplete_and_late_bells() {
    let shell = |server, pid, bell| {
        let mut s = test_session("%0", None, None, 0);
        s.pane.server_pid = server;
        s.pane.pid = pid;
        s.pid = pid;
        s.bell = bell;
        s
    };
    let read = shell(4200, 100, 1);
    let fp = stop_fingerprint(&read).expect("belled shell fingerprint");
    let mut seen = HashMap::from([("%0".into(), fp.clone())]);
    assert_eq!(session_json(&read, &seen, &HashSet::new())["unseen"], false);
    assert_eq!(
        session_json(&shell(4200, 100, 2), &seen, &HashSet::new())["unseen"],
        true
    );
    let other = test_session("%1", None, None, 0);
    let mut pruned = seen.clone();
    assert!(sync_seen(&mut pruned, std::slice::from_ref(&other)));
    assert!(!pruned.contains_key("%0"));
    assert!(!sync_seen(&mut seen, &[]));
    assert_eq!(seen.get("%0"), Some(&fp));
    for old in ["bell|shell|1", "test|idle|20|0|0|0|done"] {
        let old_seen = HashMap::from([("%0".into(), old.to_owned())]);
        assert_eq!(session_json(&read, &old_seen, &HashSet::new())["unseen"], true, "{old}");
    }
    let mut incomplete_seen = HashMap::from([("%0".into(), stop_fingerprint(&shell(0, 200, 1)).unwrap())]);
    assert_eq!(
        session_json(&shell(0, 200, 1), &incomplete_seen, &HashSet::new())["unseen"],
        false
    );
    assert_eq!(
        session_json(&shell(0, 201, 1), &incomplete_seen, &HashSet::new())["unseen"],
        true
    );
    assert!(!sync_seen(&mut incomplete_seen, &[]));
    let stopped = || {
        let mut s = test_session("%2", Some(procs::Agent::Codex), Some("idle"), 20);
        s.pane.server_pid = 4200;
        s.pane.pid = 100;
        s.pid = 100;
        s
    };
    let stopped_fp = stop_fingerprint(&stopped()).unwrap();
    let stopped_seen = HashMap::from([("%2".into(), stopped_fp.clone())]);
    let mut late = stopped();
    late.bell = 7;
    assert_eq!(stop_fingerprint(&late), Some(stopped_fp.clone()));
    assert_eq!(session_json(&late, &stopped_seen, &HashSet::new())["unseen"], false);
    let mut restarted = stopped();
    restarted.pane.server_pid = 4300;
    assert_eq!(session_json(&restarted, &stopped_seen, &HashSet::new())["unseen"], true);
    let mut recreated = stopped();
    recreated.pane.pid = 101;
    assert_eq!(session_json(&recreated, &stopped_seen, &HashSet::new())["unseen"], true);
    let old_stopped = HashMap::from([("%2".into(), "test|idle|20|0|0|0|done".into())]);
    assert_eq!(session_json(&stopped(), &old_stopped, &HashSet::new())["unseen"], true);
    let running = |server, bell| {
        let mut s = test_session("%3", Some(procs::Agent::Claude), Some("running"), 50);
        s.pane.server_pid = server;
        s.pane.pid = 100;
        s.pid = 100;
        s.bell = bell;
        s
    };
    let first = stop_fingerprint(&running(4200, 1)).unwrap();
    let running_seen = HashMap::from([("%3".into(), first)]);
    assert_eq!(
        session_json(&running(4200, 1), &running_seen, &HashSet::new())["unseen"],
        false
    );
    assert_eq!(
        session_json(&running(4200, 2), &running_seen, &HashSet::new())["unseen"],
        true
    );
    assert_eq!(
        session_json(&running(4300, 1), &running_seen, &HashSet::new())["unseen"],
        true
    );
}

#[test]
fn expected_session_matches_only_the_agent_session_in_that_pane() {
    let mut agent = test_session("%1", Some(procs::Agent::Claude), Some("idle"), 10);
    agent.state.as_mut().unwrap().session_id = Some("abc".into());
    // The CLI exited: the same pane is a shell again, whatever was last known about it.
    let mut shell = test_session("%2", None, Some("idle"), 10);
    shell.state.as_mut().unwrap().session_id = Some("abc".into());
    let unidentified = test_session("%3", Some(procs::Agent::Codex), None, 0);
    // A new CLI with no transcript yet, reported with the previous session of its directory.
    let mut guessed = test_session("%5", Some(procs::Agent::Codex), Some("idle"), 10);
    guessed.state.as_mut().unwrap().session_id = Some("abc".into());
    guessed.state.as_mut().unwrap().approx = true;
    let sessions = [agent, shell, unidentified, guessed];
    assert!(runs_session(&sessions, "%1", "abc"));
    let refused = [
        ("%1", "abd"),
        ("%1", ""),
        ("%2", "abc"),
        ("%3", "abc"),
        ("%4", "abc"),
        ("%5", "abc"),
    ];
    for (pane, expected) in refused {
        assert!(!runs_session(&sessions, pane, expected), "{pane} {expected}");
    }
    assert_eq!(expected_session_refusal(&sessions, "%1", "abc"), None);
    assert_eq!(
        expected_session_refusal(&sessions, "%1", "abd"),
        Some("pane does not run the expected session")
    );
    assert_eq!(
        expected_session_refusal(&sessions, "%3", "abc"),
        Some("agent state is unknown")
    );
    assert_eq!(
        expected_session_refusal(&sessions, "%5", "abc"),
        Some("agent state is a guess")
    );
}

#[test]
fn only_an_idle_agent_without_a_pending_question_takes_a_new_message() {
    let idle = test_session("%1", Some(procs::Agent::Claude), Some("idle"), 10);
    let working = test_session("%2", Some(procs::Agent::Claude), Some("working"), 10);
    let approving = test_session("%3", Some(procs::Agent::Codex), Some("needs_you"), 10);
    let mut asking = test_session("%4", Some(procs::Agent::Claude), Some("idle"), 10);
    asking.pending_questions = 1;
    let mut guessed = test_session("%5", Some(procs::Agent::Codex), Some("idle"), 10);
    guessed.state.as_mut().unwrap().approx = true;
    let unknown = test_session("%6", Some(procs::Agent::Codex), None, 0);
    let shell = test_session("%7", None, Some("idle"), 10);
    let sessions = [idle, working, approving, asking, guessed, unknown, shell];
    assert_eq!(idle_refusal(&sessions, "%1"), None);
    for (pane, why) in [
        ("%2", "agent is not idle"),
        ("%3", "agent is not idle"),
        ("%4", "agent waits for an answer"),
        ("%5", "agent state is a guess"),
        ("%6", "agent state is unknown"),
        ("%7", "pane does not run an agent"),
        ("%8", "pane does not run an agent"),
    ] {
        assert_eq!(idle_refusal(&sessions, pane), Some(why), "{pane}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn opencode_delivery_distinguishes_a_real_non_standalone_process_from_unknown() {
    use std::io::{Read, Write};
    use std::process::{Child, Command, Stdio};

    struct LiveChild(Child);
    impl Drop for LiveChild {
        fn drop(&mut self) {
            let _ = self.0.wait();
        }
    }

    let mut cat = Command::new("/bin/cat");
    cat.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = LiveChild(cat.spawn().unwrap());
    child.0.stdin.as_mut().unwrap().write_all(b"r").unwrap();
    child.0.stdout.as_mut().unwrap().read_exact(&mut [0]).unwrap();

    let row = |s: &Session| session_json(s, &HashMap::new(), &HashSet::new());
    let mut readable = test_session("%1", Some(procs::Agent::OpenCode), Some("idle"), 10);
    readable.pid = child.0.id() as i32;
    assert_eq!(row(&readable)["delivery"], "none");
    let mut unreadable = test_session("%2", Some(procs::Agent::OpenCode), Some("idle"), 10);
    unreadable.pid = i32::MAX;
    assert_eq!(row(&unreadable)["delivery"], "unknown");
    let typed = test_session("%3", Some(procs::Agent::Codex), Some("idle"), 10);
    assert_eq!(row(&typed)["delivery"], "typed");
    let shell = test_session("%4", None, Some("running"), 0);
    assert_eq!(row(&shell)["delivery"], "none");
}

#[test]
fn input_is_taken_only_when_the_adapter_reports_it_clear() {
    assert_eq!(input_refusal(Some(true)), None);
    assert_eq!(input_refusal(Some(false)), Some("agent input is not clear"));
    assert_eq!(
        input_refusal(None),
        Some("agent does not report whether its input is clear")
    );
}

#[test]
fn an_external_agent_speaks_for_its_own_input() {
    let screen = tmux::Screen {
        cursor: tmux::Cursor::default(),
        text: "any prompt".into(),
        width: 80,
        height: 1,
        mouse: false,
        mode: String::new(),
    };
    let external = |pane: &str, clear: Option<bool>| {
        let mut s = test_session(pane, None, Some("idle"), 10);
        s.ext_agent = Some("some-agent".into());
        s.input_clear = clear;
        s
    };
    let sessions = [
        external("%1", Some(true)),
        external("%2", Some(false)),
        external("%3", None),
    ];
    for (pane, clear) in [("%1", Some(true)), ("%2", Some(false)), ("%3", None), ("%4", None)] {
        assert_eq!(reported_input(&sessions, pane, &screen), clear, "{pane}");
    }
    // With its session and exactness reported, the same guards admit it as a built-in.
    let mut vouched = external("%5", Some(true));
    vouched.state.as_mut().unwrap().session_id = Some("s-1".into());
    let mut guessed = external("%6", Some(true));
    guessed.state.as_mut().unwrap().session_id = Some("s-1".into());
    guessed.state.as_mut().unwrap().approx = true;
    let sessions = [vouched, guessed];
    assert!(runs_session(&sessions, "%5", "s-1") && idle_refusal(&sessions, "%5").is_none());
    assert!(!runs_session(&sessions, "%6", "s-1") && idle_refusal(&sessions, "%6").is_some());
}

/// An idle OpenCode session refuses guarded input whatever its prompt box shows: a box that looks
/// empty can hide a draft scrolled above its visible rows, and a person can type between this check
/// and the Enter. So an exit, a delivery or a nudge never reaches it, and its owner quits it by hand.
#[test]
fn an_opencode_prompt_that_looks_empty_still_refuses_input() {
    let sessions = [test_session("%1", Some(procs::Agent::OpenCode), Some("idle"), 10)];
    let screen = |draft: &str, x: u32, y: u32| tmux::Screen {
        cursor: tmux::Cursor { x, y, visible: true },
        text: [
            "  ┃",
            &format!("  ┃  {draft}"),
            "  ┃",
            "  ┃  Build · Big Pickle OpenCode",
            "  ╹▀▀▀▀",
        ]
        .join("\n"),
        width: 80,
        height: 5,
        mouse: false,
        mode: String::new(),
    };
    for (draft, x, y) in [("", 5, 1), ("HUMAN-DRAFT", 16, 1), ("", 30, 4)] {
        assert_eq!(
            check_idle(&sessions, "%1", &screen(draft, x, y)),
            Err((409, "agent does not report whether its input is clear".to_owned())),
            "{draft:?} at {x},{y}"
        );
    }
}

fn contract_session() -> Session {
    let mut s = test_session("%9", Some(procs::Agent::Claude), Some("working"), 1_700_000_000_000);
    s.pane.session = "work".into();
    s.pane.session_id = "$2".into();
    s.pane.window = "1".into();
    s.pane.window_name = "editor".into();
    s.pane.pane = "2".into();
    s.pane.top = 10;
    s.pane.left = 80;
    s.pane.pid = 42;
    s.pane.path = "/repo".into();
    s.pid = 42;
    s.cwd = "/repo".into();
    s.latest_request = Some("fix bug".into());
    s.latest_response = Some("fixed".into());
    s.activity = Some("Edit main.rs".into());
    s.task = Some(crate::file_state::Task {
        started_at: 1_700_000_000_000,
        finished_at: None,
    });
    s.pending_questions = 1;
    s
}

const REQUIRED_SESSION_KEYS: &[&str] = &[
    "pane",
    "target",
    "tmux_session",
    "window_index",
    "window_name",
    "pane_index",
    "position",
    "agent",
    "cwd",
    "branch",
    "state",
    "state_at",
    "state_approx",
    "unseen",
    "task",
    "pending_questions",
    "latest_request",
    "latest_response",
    "activity",
];

const REQUIRED_SCREEN_KEYS: &[&str] = &["cursor", "text", "width", "height", "mouse", "mode"];

#[test]
fn api_schema_contract_matches_frontend_protocol() {
    let s = contract_session();
    let row = session_json(&s, &HashMap::new(), &HashSet::new());
    let obj = row.as_object().expect("session_json is object");
    for key in REQUIRED_SESSION_KEYS {
        assert!(obj.contains_key(*key), "missing required /api/sessions key: {key}");
    }
    let screen = serde_json::to_value(tmux::Screen {
        cursor: tmux::Cursor {
            x: 4,
            y: 2,
            visible: true,
        },
        text: "hi".into(),
        width: 80,
        height: 24,
        mouse: true,
        mode: String::new(),
    })
    .unwrap();
    let sobj = screen.as_object().expect("Screen is object");
    for key in REQUIRED_SCREEN_KEYS {
        assert!(sobj.contains_key(*key), "missing required /api/screen key: {key}");
    }
    let list = vec![serde_json::json!({"pane":"%1"})];
    let one = super::routes::session_tag(&list, Some("a"));
    assert_eq!(one, super::routes::session_tag(&list, Some("a")));
    assert_ne!(one, super::routes::session_tag(&list, Some("b")));
    assert_ne!(one, super::routes::session_tag(&list, None));
    assert_ne!(
        one,
        super::routes::session_tag(&vec![serde_json::json!({"pane":"%2"})], Some("a"))
    );
}

#[test]
fn keys_from_a_non_browser_client_do_not_hold_back_push() {
    use super::routes::shows_user_presence as presence;
    assert!(presence("/api/keys", true));
    assert!(!presence("/api/keys", false));
    assert!(presence("/api/seen", false));
    assert!(!presence("/api/settings", true));
}

mod preview_address {
    use super::super::http_util::{Sandboxed, sandboxed};

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    fn fetch(url: &str) -> Sandboxed<'_> {
        sandboxed(url, KEY, false)
    }

    fn navigate(url: &str) -> Sandboxed<'_> {
        sandboxed(url, KEY, true)
    }

    /// The preview and its own files: every relative link keeps the key.
    #[test]
    fn is_served_with_the_key() {
        let page = format!("/view/{KEY}/0/work/index.html");
        assert_eq!(fetch(&page), Sandboxed::View("0/work/index.html"));
        assert_eq!(navigate(&page), Sandboxed::View("0/work/index.html"));
        let script = format!("/view/{KEY}/0/work/app.js?v=2");
        assert_eq!(fetch(&script), Sandboxed::View("0/work/app.js"));
        let asset = format!("/ext/{KEY}/csv-view/dist/main.js");
        assert_eq!(fetch(&asset), Sandboxed::Ext("csv-view/dist/main.js"));
        assert_eq!(fetch("/ext/theme.css"), Sandboxed::Theme);
    }

    /// A page that was not given the address cannot fetch a file by writing the rest of it.
    #[test]
    fn is_refused_to_a_fetch_without_the_key() {
        for guess in [
            "/view/0/work/secret.txt",
            "/view/%250/work/secret.txt",
            "/view/0123456789abcdef0123456789abcdee/0/work/secret.txt",
            "/view/0123456789ABCDEF0123456789ABCDEF/0/work/secret.txt",
            "/view/0123456789abcdef0123456789abcdef",
            "/view//0/work/secret.txt",
            "/ext/csv-view/index.html",
            "/ext/csv-view/extension.json",
            "/ext/theme.css/x",
            "/view/",
            "/api/file",
        ] {
            assert_eq!(fetch(guess), Sandboxed::Refused, "{guess}");
        }
    }

    /// The dashboard opens a preview by navigating a frame or a tab, which is sent on.
    #[test]
    fn is_where_a_navigation_without_the_key_is_sent() {
        let to = |address: String| Sandboxed::Redirect(address);
        let page = format!("/view/{KEY}/0/work/index.html");
        assert_eq!(navigate("/view/0/work/index.html"), to(page.clone()));
        let entry = format!("/ext/{KEY}/csv-view/index.html");
        assert_eq!(navigate("/ext/csv-view/index.html"), to(entry));
        // A key from before a restart is replaced, not kept as the pane.
        let old = "/view/ffffffffffffffffffffffffffffffff/0/work/index.html";
        assert_eq!(navigate(old), to(page));
        assert_eq!(navigate("/api/file"), Sandboxed::Refused);
    }

    #[test]
    fn keeps_the_query_and_an_extension_id_shaped_like_a_key() {
        let to = |address: String| Sandboxed::Redirect(address);
        let page = format!("/view/{KEY}/0/work/index.html?tab=2");
        assert_eq!(navigate("/view/0/work/index.html?tab=2"), to(page.clone()));
        let old = "/view/ffffffffffffffffffffffffffffffff/0/work/index.html?tab=2";
        assert_eq!(navigate(old), to(page));
        let id = "ffffffffffffffffffffffffffffffff";
        let entry = format!("/ext/{KEY}/{id}/index.html");
        assert_eq!(navigate(&format!("/ext/{id}/index.html")), to(entry));
    }
    /// Only a segment shaped like a key is taken for an old one.
    #[test]
    fn keeps_a_first_segment_that_is_no_key() {
        for kept in ["f".repeat(33), "z".repeat(32), format!("0{}", "z".repeat(31))] {
            let sent = Sandboxed::Redirect(format!("/view/{KEY}/{kept}/0/index.html"));
            assert_eq!(navigate(&format!("/view/{kept}/0/index.html")), sent);
        }
    }
}

/// The same rule where requests arrive: the origin check, the route and the headers.
mod requests;
