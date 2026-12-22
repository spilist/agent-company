use super::Workspace;
#[cfg(target_os = "linux")]
use serde_json::Value;

pub(super) fn login(user: &str) -> String {
    [user, "fixture.test"].join("@")
}

fn user_header(user: &str) -> String {
    format!("Tailscale-User-Login: {}\r\n", login(user))
}

fn via_proxy(user: &str) -> String {
    format!("{}X-Forwarded-For: 100.64.0.1\r\n", user_header(user))
}

fn identity(w: &Workspace, headers: &str) -> (String, String) {
    get(w, "identity", headers)
}

fn get(w: &Workspace, route: &str, headers: &str) -> (String, String) {
    let address = w
        .endpoint
        .trim_start_matches("http://")
        .trim_end_matches("/agent-company");
    ask(address, route, headers)
}

fn ask(address: &str, route: &str, headers: &str) -> (String, String) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(address).unwrap();
    stream.write_all(format!("GET /agent-company/api/{route} HTTP/1.1\r\nHost: localhost\r\n{headers}Connection: close\r\n\r\n").as_bytes()).unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    let (head, body) = reply.split_once("\r\n\r\n").unwrap();
    (head.lines().next().unwrap().into(), body.into())
}

#[test]
#[cfg(target_os = "linux")]
fn only_the_configured_tailnet_login_receives_the_commander_credential() {
    let w = Workspace::new();
    let name = &user_header("commander");
    let from = |source: &str| format!("X-Forwarded-For: {source}\r\n");
    let login = &via_proxy("commander");
    let routes = std::fs::read_to_string("/proc/net/fib_trie").unwrap_or_default();
    let mut local = routes
        .lines()
        .zip(routes.lines().skip(1))
        .filter_map(|(address, kind)| {
            let address = address.trim().strip_prefix("|-- ")?;
            (kind.contains("host LOCAL") && address.starts_with("100.")).then_some(address)
        });
    let own = local.next().unwrap_or("127.0.0.2");
    for refused in [
        String::new(),
        from("100.64.0.1"),
        via_proxy("visitor"),
        via_proxy("Commander"),
        format!("{login}{}", user_header("visitor")),
        name.into(),
        format!("{name}{}", from("127.0.0.1")),
        format!("{name}{}", from(own)),
        format!("{login}{}", from("100.64.0.2")),
        format!("{name}{}", from("100.64.0.2, 100.64.0.1")),
        format!("{name}{}", from("100.64.0.1:443")),
        format!("{name}{}", from("unknown")),
        format!("{name}{}", from("172.17.0.2")),
        format!("{name}{}", from("192.0.2.1")),
        format!("{name}{}", from("100.63.255.255")),
        format!("{name}{}", from("100.128.0.0")),
        format!("{name}{}", from("100.192.0.1")),
        format!("{name}{}", from("101.64.0.1")),
        format!("{name}{}", from("fd7a:115c:a1df:ffff::1")),
        format!("{name}{}", from("fd7a:115c:a1e1::1")),
        format!("{name}{}", from("fd7b:115c:a1e0::1")),
        format!("{name}{}", from("fd7a:115d:a1e0::1")),
        format!("{name}{}", from("::ffff:100.64.0.1")),
        format!("{login}{}", from("é")),
    ] {
        let (status, body) = identity(&w, &refused);
        assert!(status.contains("404"), "{refused:?} {status}");
        assert!(!body.contains("credential"));
    }
    let (status, body) = identity(&w, &format!("{login}Origin: https://elsewhere.test\r\n"));
    assert!(status.contains("403"), "{status}");
    assert!(!body.contains("credential"));
    let (status, body) = identity(&w, &format!("{login}Sec-Fetch-Site: cross-site\r\n"));
    assert!(status.contains("403"), "{status}");
    assert!(!body.contains("credential"));
    for allowed in [
        "100.64.0.0",
        "100.127.255.255",
        "fd7a:115c:a1e0::",
        "fd7a:115c:a1e0:ffff:ffff:ffff:ffff:ffff",
    ] {
        let (status, _) = identity(&w, &format!("{name}{}", from(allowed)));
        assert!(status.contains("200"), "{allowed} {status}");
    }
    let (status, _) = get(&w, "state", login);
    assert!(status.contains("401"), "{status}");
    let (status, body) = identity(&w, login);
    assert!(status.contains("200"), "{status}");
    let start = body.find('{').unwrap();
    let end = body.rfind('}').unwrap();
    let granted: Value = serde_json::from_str(&body[start..=end]).unwrap();
    assert_eq!(
        granted["credential"].as_str().unwrap(),
        std::fs::read_to_string(w.credential("commander")).unwrap()
    );
}

#[test]
#[cfg(target_os = "linux")]
fn an_unlisted_local_socket_learns_nothing_about_the_configured_login() {
    let w = Workspace::new();
    let port = w.endpoint.rsplit(':').next().unwrap();
    let mapped = format!(
        "[::ffff:127.0.0.1]:{}",
        port.trim_end_matches("/agent-company")
    );
    let answer = |headers: &str| ask(&mapped, "identity", headers);
    let (status, body) = answer(&via_proxy("commander"));
    assert!(status.contains("503"), "{status}");
    assert!(!body.contains("credential"));
    let strip = |(status, body): (String, String)| (status, body.contains("could not be checked"));
    let right = strip((status, body));
    assert_eq!(strip(answer(&via_proxy("visitor"))), right);
    assert_eq!(strip(answer("X-Forwarded-For: 100.64.0.1\r\n")), right);
}

#[test]
#[cfg(not(target_os = "linux"))]
fn a_host_without_proxy_owner_evidence_never_returns_a_credential() {
    let w = Workspace::new();
    let (status, body) = identity(&w, &via_proxy("commander"));
    assert!(status.contains("404"), "{status}");
    assert!(!body.contains("credential\""));
}

#[test]
fn a_local_client_that_is_not_the_proxy_user_receives_no_credential() {
    use std::os::unix::fs::MetadataExt;
    let mut w = Workspace::empty();
    std::fs::write(w.directory.path().join("root-proxy"), "").unwrap();
    if std::fs::metadata(w.directory.path()).unwrap().uid() == 0 {
        return;
    }
    w.start();
    let (status, body) = identity(&w, &via_proxy("commander"));
    assert!(status.contains("404"), "{status}");
    assert!(!body.contains("credential"));
}
