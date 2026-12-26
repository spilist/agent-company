use super::*;
use crate::workspace::worker::{
    generated::Progress,
    loop_rows_tests::{in_a_child, repository},
};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::Path,
    time::{Duration, SystemTime},
};

const MIN: u64 = 60_000;
const SHELL: u64 = 2_000_000_000;
const DOWN: &str = "http://127.0.0.1:1";

fn overlord(turn: u64) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
        while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
        let body = serde_json::json!({"sessions":[{
            "pane":"%1","state":"working","state_approx":false,"pending_questions":0,
            "session_id":null,"latest_request":null,"agent":"claude",
            "pid":SHELL,"started":7,"task":{"started_at":turn}
        }]})
        .to_string();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    base
}

fn read(base: &str, at: u64) -> (Member, Progress) {
    let row = members(base, at).unwrap().remove(0);
    let prev = if row.candidate {
        Progress::Candidate
    } else {
        Progress::Running
    };
    let class = crate::workspace::worker::generated::progress(
        row.readable,
        row.advanced_at,
        row.sampled_at,
        prev,
    );
    (row, class)
}

#[test]
fn an_overlord_outage_leaves_a_pane_member_unknown_until_the_next_reading() {
    in_a_child(|root| {
        repository(root);
        let claim = crate::slots::claim(&root.join("repo"), "w1", "HEAD").unwrap();
        let files = Path::new(claim["tree"].as_str().unwrap()).join(".worker");
        std::fs::create_dir_all(&files).unwrap();
        let record = files.join("worker.json");
        std::fs::write(
            &record,
            serde_json::json!({"agent":"claude","task":"t","pane":"%1","pid":SHELL,"started":7})
                .to_string(),
        )
        .unwrap();
        std::fs::File::options()
            .write(true)
            .open(&record)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(30 * 60))
            .unwrap();
        let now = millis(SystemTime::now()).unwrap();

        let mut unread = Vec::new();
        for minute in [0, 2] {
            let (row, class) = read(DOWN, now + minute * MIN);
            assert_eq!(class, Progress::Unknown, "minute {minute}");
            assert!(!row.candidate && !row.readable, "minute {minute}");
            assert_eq!(row.name.as_deref(), Some("w1"));
            unread.push((row.sampled_at, row.advanced_at));
        }
        assert_eq!(unread, [(0, 0), (0, 0)], "an outage records no sample");
        let first = now - MIN;
        read(&overlord(first), now + 4 * MIN);
        let (row, class) = read(&overlord(first), now + 6 * MIN);
        assert_eq!(
            (class, row.candidate, row.advanced_at),
            (Progress::Running, false, first),
            "the turn dates the member, not the older worker record"
        );

        let (lost, class) = read(DOWN, now + 30 * MIN);
        assert_eq!(class, Progress::Unknown);
        assert_eq!(
            (lost.sampled_at, lost.advanced_at, lost.candidate),
            (row.sampled_at, row.advanced_at, false),
            "an outage keeps the last real reading"
        );
        let (row, class) = read(&overlord(now + 31 * MIN), now + 32 * MIN);
        assert_eq!(
            (class, row.kinds, row.advanced_at),
            (Progress::Recovered, vec![Kind::Turn], now + 32 * MIN)
        );

        let (row, class) = read(&overlord(now + 31 * MIN), now + 60 * MIN);
        assert_eq!(
            (class, row.candidate),
            (Progress::Candidate, true),
            "a listed pane whose turn stood still is still a stall candidate"
        );
    });
}
