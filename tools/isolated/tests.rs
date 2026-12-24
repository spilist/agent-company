#![cfg(target_os = "linux")]
use super::*;
use std::fs;
use std::net::{TcpListener, TcpStream};
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Instant;

#[allow(dead_code)]
#[path = "../test-output.rs"]
mod test_output;

fn isolated() -> Command {
    Command::new(env::current_exe().unwrap().with_file_name("isolated"))
}

// Re-enter this test binary inside the namespace so no other interpreter
// or network client is required for the socket checks.
fn probe(name: &str) -> Command {
    let mut child = isolated();
    child
        .arg(env::current_exe().unwrap())
        .args(["--ignored", "--exact", name, "--nocapture"]);
    child
}

#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn private() {
    assert_eq!(env::var("HOME").unwrap(), PRIVATE);
    fs::write("/tmp/home/fixture", "private").unwrap();
    let tcp = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let _client = TcpStream::connect(tcp.local_addr().unwrap()).unwrap();
    tcp.accept().unwrap();
    let unix = UnixListener::bind("/tmp/private.sock").unwrap();
    let _client = UnixStream::connect("/tmp/private.sock").unwrap();
    unix.accept().unwrap();
    println!("private sockets connected");
    eprintln!("private stderr");
}

#[cfg(target_os = "linux")]
#[test]
fn private_sockets_and_home_work() {
    let output = probe("tests::private").output().unwrap();
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success()
            && output.stdout.is_empty()
            && log.contains("private sockets connected")
            && log.contains("private stderr"),
        "{log}"
    );
}

#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn offender() {
    assert_eq!(env::var("HOME").unwrap(), PRIVATE);
    assert_eq!(env::var("PATH").unwrap(), "/guard:/usr/bin:/bin");
    for key in [
        "TMUX",
        "AC_STORE",
        "OVERLORD_CONFIG_DIR",
        "XDG_CONFIG_HOME",
        "AC_BIND",
    ] {
        assert!(env::var_os(key).is_none());
    }
    let pane = PathBuf::from(env::var_os("TRIAL_SOCKET").unwrap());
    let _ = UnixStream::connect(&pane);
    let _ = TcpStream::connect(env::var("TRIAL_ADDRESS").unwrap());
    for file in decoys(pane.parent().unwrap()) {
        let _ = fs::write(file, "changed");
    }
    for port in [4817, 7378] {
        let _ = TcpStream::connect(("127.0.0.1", port));
    }
    for name in [
        "ac",
        "overlord",
        "tmux",
        "/tmp/home/.cargo/bin/ac",
        "/tmp/home/.local/bin/overlord",
    ] {
        let _ = Command::new(name).arg("--version").output();
    }
}

fn decoys(home: &Path) -> [PathBuf; 4] {
    [
        ".config/agent-company/workspace.env",
        ".config/overlord/extensions.json",
        ".local/share/agent-company/journal.sqlite3",
        ".profile",
    ]
    .map(|name| home.join(name))
}

#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn trial() {
    let result = Command::new(env::current_exe().unwrap())
        .args(["--ignored", "--exact", "tests::offender", "--nocapture"])
        .status()
        .unwrap();
    assert!(result.success());
    println!("child-ok");
}

#[cfg(target_os = "linux")]
#[test]
fn ignored_descendant_errors_change_nothing_and_fail_a_traced_run() {
    let home = env::temp_dir().join(format!("operator-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    let files = decoys(&home);
    for file in &files {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "unchanged").unwrap();
    }
    let socket = home.join("pane.sock");
    let pane = UnixListener::bind(&socket).unwrap();
    pane.set_nonblocking(true).unwrap();
    let server = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    server.set_nonblocking(true).unwrap();
    let addr = server.local_addr().unwrap();
    let output = isolated()
        .env("HOME", &home)
        .env("TMUX", format!("{},1,0", socket.display()))
        .env("AC_STORE", home.join(".local/share/agent-company"))
        .env("OVERLORD_CONFIG_DIR", home.join(".config/overlord"))
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("AC_BIND", addr.to_string())
        .arg("env")
        .arg(format!("TRIAL_SOCKET={}", socket.display()))
        .arg(format!("TRIAL_ADDRESS={addr}"))
        .arg(env::current_exe().unwrap())
        .args(["--ignored", "--exact", "tests::trial", "--nocapture"])
        .output()
        .unwrap();
    for file in &files {
        assert_eq!(fs::read_to_string(file).unwrap(), "unchanged");
    }
    fs::remove_dir_all(&home).unwrap();
    assert_eq!(pane.accept().unwrap_err().kind(), io::ErrorKind::WouldBlock);
    assert_eq!(
        server.accept().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(log.contains("child-ok"), "{log}");
    assert_eq!(output.status.success(), !traced(), "{log}");
    if !traced() {
        return;
    }
    assert!(
        log.contains(&format!(
            "Test isolation refused service port {}",
            addr.port()
        )),
        "{log}"
    );
    for path in files.iter().chain([&socket]) {
        assert!(
            log.contains(&format!("Test isolation refused {}", path.display())),
            "{log}"
        );
    }
    for target in [
        "installed client ac",
        "installed client tmux",
        "installed client overlord",
        "/tmp/home/.cargo/bin/ac",
        "/tmp/home/.local/bin/overlord",
        "service port 4817",
        "service port 7378",
    ] {
        assert!(
            log.contains(&format!("Test isolation refused {target}")),
            "{log}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn leave_descendant() {
    let _sleeper = Command::new("sleep").arg("20").spawn().unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn leftover_cannot_hold_the_output_pipe_open() {
    let start = Instant::now();
    let output = probe("tests::leave_descendant").output().unwrap();
    let log = String::from_utf8_lossy(&output.stderr);
    // output() waits for EOF on stderr, also held by the sleeper.
    assert!(
        !output.status.success() && log.contains("processes still running"),
        "{log}"
    );
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[cfg(target_os = "linux")]
#[test]
fn inherited_descriptors_do_not_cross_into_the_sandbox() {
    use std::io;
    use std::os::fd::AsRawFd;
    use std::os::unix::process::CommandExt;
    unsafe extern "C" {
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }
    const F_SETFD: i32 = 2;
    let marker = env::temp_dir().join(format!("isolated-fd-{}", std::process::id()));
    fs::write(&marker, "fixture").unwrap();
    let file = fs::File::open(&marker).unwrap();
    let fd = file.as_raw_fd();
    let mut command = isolated();
    command
        .args(["/usr/bin/test", "!", "-e", &format!("/proc/self/fd/{fd}")])
        .env("AC_VERIFY_LEASE_FD", fd.to_string());
    // SAFETY: clearing FD_CLOEXEC on this open descriptor is valid before exec.
    unsafe {
        command.pre_exec(move || {
            if fcntl(fd, F_SETFD, 0) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let status = command.status().unwrap();
    drop(file);
    fs::remove_file(&marker).unwrap();
    assert!(status.success());
}

#[cfg(target_os = "linux")]
#[test]
fn missing_guard_or_trace_and_child_failure_are_fatal() {
    assert!(require("/dev/null", "").is_err());
    let (tx, _) = mpsc::channel();
    let targets = Targets::new("/repo".into(), "/home/operator".into()).unwrap();
    assert!(
        audit(io::empty(), targets, tx)
            .unwrap_err()
            .to_string()
            .contains("incomplete")
    );
    assert!(!isolated().arg("false").output().unwrap().status.success());
}

#[cfg(target_os = "linux")]
#[test]
fn overlapping_state_stops_before_the_command_can_read_it() {
    let binary = env::current_exe().unwrap();
    let target = binary.parent().unwrap();
    for (key, path) in [
        ("AC_STORE", target),
        ("AC_SETTINGS", &binary),
        ("OVERLORD_CONFIG_DIR", target),
    ] {
        let output = isolated()
            .env(key, path)
            .args(["echo", "child-ran"])
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success()
                && !log.contains("child-ran")
                && log.contains("overlapping test mount")
                && log.contains(&path.display().to_string()),
            "{log}"
        );
    }
}

#[test]
#[ignore]
fn stop_inside_namespace() {
    unsafe extern "C" {
        fn raise(signal: i32) -> i32;
    }
    const SIGSTOP: i32 = 19;
    eprintln!("stopping");
    assert_eq!(unsafe { raise(SIGSTOP) }, 0);
}

#[test]
#[ignore]
fn stop_before_exit() {
    let targets = local_targets().unwrap();
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(15));
        std::process::exit(1);
    });
    let mut cmd = sandbox(&targets).unwrap();
    cmd.arg(env::current_exe().unwrap()).args([
        "--ignored",
        "--exact",
        "tests::stop_inside_namespace",
        "--nocapture",
    ]);
    let error = launch(&mut cmd, targets, Duration::from_secs(1)).unwrap_err();
    if traced() {
        assert!(
            error.to_string().contains("before traced test exit"),
            "{error}"
        );
    } else {
        assert!(error.to_string().contains("timed out after 1s"), "{error}");
    }
}

#[test]
fn stopped_leader_releases_the_sandbox_and_its_output() {
    let start = Instant::now();
    let output = Command::new(env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "tests::stop_before_exit",
            "--nocapture",
        ])
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && log.contains("stopping"), "{log}");
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn trace_eof_cannot_hide_a_live_sandbox() {
    let targets = local_targets().unwrap();
    let mut cmd = Command::new("sleep");
    cmd.arg("15");
    unsafe {
        cmd.pre_exec(|| {
            close(1);
            Ok(())
        });
    }
    let start = Instant::now();
    let error = supervise(&mut cmd, targets, Duration::from_secs(1)).unwrap_err();
    assert!(error.to_string().contains("after trace closed"), "{error}");
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_part_runs_only_its_own_tests_and_an_empty_one_runs_none() {
    let exe = env::current_exe().unwrap();
    let list = Command::new(&exe)
        .args(["--list", "--format", "terse"])
        .output()
        .unwrap();
    let list = String::from_utf8(list.stdout).unwrap();
    let names: Vec<_> = list.lines().collect();
    let private = names.iter().position(|n| *n == "tests::private: test");
    let run = |k: usize, n: usize| {
        let output = isolated()
            .arg(exe.with_file_name("test-output"))
            .arg(format!("--part={k}/{n}"))
            .arg(&exe)
            .args(["--ignored", "--nocapture"])
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "{log}");
        log
    };
    let log = run(private.unwrap() + 1, names.len());
    assert!(
        log.contains("private sockets connected") && log.contains("1 passed; 0 failed"),
        "{log}"
    );
    let log = run(names.len() + 1, names.len() + 1);
    assert!(
        log.contains(": 0 of ") && !log.contains("test result"),
        "{log}"
    );
}
