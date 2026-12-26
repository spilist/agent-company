use super::*;
use std::{
    fs,
    os::unix::{fs::PermissionsExt, net::UnixDatagram},
};

#[test]
fn a_failed_import_and_a_new_statement_each_wait_for_the_interval_and_then_reach_a_poll() {
    let (mut w, home) = watched();
    let directory = w.directory.path().to_owned();
    w.stop();
    fs::write(directory.join("terminal-admission-enabled"), "").unwrap();
    w.start();
    let a = home.join("a.jsonl");
    let mut rows = vec![typed(A, "a-1", 1, "First to A.")];
    log(&a, &rows);
    import(&w, &a);
    rows.push(typed(A, "a-2", 5, "Second to A, never imported."));
    log(&a, &rows);
    hook(&home, &[(A, &a, at(5))]);

    let _journal = w.hold_revision();
    let archive = w.store.join("conversations.sqlite3");
    let mode = fs::metadata(&archive).unwrap().permissions().mode();
    fs::set_permissions(&archive, fs::Permissions::from_mode(mode & !0o222)).unwrap();
    let admission = UnixDatagram::bind(directory.join("terminal-admission.sock")).unwrap();
    // The server's own pass asks for the import, so the signal is waited for.
    admission
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let admitted = || {
        let mut signal = [0; 128];
        let length = admission.recv(&mut signal).expect("an admitted import");
        assert_eq!(&signal[..length], A.as_bytes());
    };
    let waits = |known: Option<&str>, shown: &[&str]| {
        let (status, tag, body) = state(&w, known);
        assert_eq!(status, 200, "{body}");
        assert_eq!(words(&body["terminal"]), shown, "{body}");
        assert_eq!(body["terminal"]["captured_later"], 1, "{body}");
        tag.unwrap()
    };
    let due = directory.join("terminal-admission.due");
    let expires = |tag: String, before: &[&str], after: &[&str]| {
        assert_eq!(state(&w, Some(&tag)).0, 304);
        admission.set_nonblocking(true).unwrap();
        assert_eq!(
            admission.recv(&mut [0; 128]).unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock,
            "unexpected earlier retry admission"
        );
        admission.set_nonblocking(false).unwrap();
        fs::write(&due, "").unwrap();
        state(&w, Some(&tag));
        admitted();
        let (tag, _) = poll_until(
            &w,
            Some(tag),
            false,
            |body| behind(&body["terminal"], before) || current(&body["terminal"], after),
            |body| current(&body["terminal"], after),
        );
        fs::remove_file(&due).unwrap();
        // A pass while the interval was open may have asked again.
        std::thread::sleep(Duration::from_millis(500));
        admission.set_nonblocking(true).unwrap();
        while admission.recv(&mut [0; 128]).is_ok() {}
        admission.set_nonblocking(false).unwrap();
        tag
    };

    let tag = waits(None, &["a-1"]);
    admitted();
    let end = Instant::now() + Duration::from_secs(30);
    while !fs::read_to_string(directory.join("server.stderr"))
        .unwrap_or_default()
        .contains("ac terminal import failed session=\"fixture-worker-a\"")
    {
        assert!(
            Instant::now() < end,
            "the read-only archive import never failed"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    fs::set_permissions(&archive, fs::Permissions::from_mode(mode)).unwrap();
    let tag = expires(tag, &["a-1"], &["a-1", "a-2"]);

    rows.push(typed(A, "a-3", 6, "Third to A."));
    log(&a, &rows);
    hook(&home, &[(A, &a, at(6))]);
    let tag = waits(Some(&tag), &["a-1", "a-2"]);
    expires(tag, &["a-1", "a-2"], &["a-1", "a-2", "a-3"]);
}
