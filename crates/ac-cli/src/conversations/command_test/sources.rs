use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

fn ac(store: &Path, arguments: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command.args(arguments).arg(store);
    command
}

fn done(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn log(session: &str, messages: &[(&str, &str)]) -> Vec<u8> {
    let mut data = format!(
        "{}\n",
        json!({"type": "session_meta", "payload": {"id": session}})
    );
    for (id, text) in messages {
        let record = json!({"type": "response_item", "timestamp": "2026-12-08T00:00:00.000Z",
            "payload": {"type": "message", "id": id, "role": "user",
                "content": [{"type": "input_text", "text": text}]}});
        data.push_str(&format!("{record}\n"));
    }
    data.into_bytes()
}

struct Archive {
    directory: tempfile::TempDir,
    store: PathBuf,
}

impl Archive {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("store");
        Self { directory, store }
    }

    fn import(&self, name: &str, bytes: &[u8]) -> Output {
        let path = self.directory.path().join(name);
        fs::write(&path, bytes).unwrap();
        ac(&self.store, &["conversations", "import", "codex"])
            .arg(path)
            .output()
            .unwrap()
    }

    fn migrate(&self, option: &str) -> Output {
        ac(&self.store, &["conversations", "migrate-sources"])
            .arg(option)
            .output()
            .unwrap()
    }

    fn database(&self) -> Connection {
        Connection::open(self.store.join("conversations.sqlite3")).unwrap()
    }

    fn file(&self, name: &str) -> PathBuf {
        self.store.join("sources").join(name)
    }

    /// Turns the store into what the executable before containers left: one file per snapshot.
    fn make_original(&self, snapshots: &[&[u8]]) {
        let db = self.database();
        for bytes in snapshots {
            let name = digest(bytes);
            fs::write(self.file(&format!("{name}.jsonl")), bytes).unwrap();
            db.execute("DELETE FROM stored_snapshots WHERE digest = ?1", [&name])
                .unwrap();
        }
        db.execute_batch("DROP TABLE stored_snapshots; DROP TABLE containers;")
            .unwrap();
        for entry in fs::read_dir(self.store.join("sources")).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|kind| kind == "container") {
                fs::remove_file(path).unwrap();
            }
        }
    }

    /// Lets a writer append and sync but not commit, then kills it once `file` holds `bytes`.
    fn kill_before_commit(&self, mut command: Command, file: &Path, bytes: u64) {
        let reader = self.database();
        reader
            .execute_batch("BEGIN; SELECT count(*) FROM snapshots;")
            .unwrap();
        let mut child = command
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let started = Instant::now();
        while fs::metadata(file).map(|found| found.len()).unwrap_or(0) < bytes {
            assert!(
                started.elapsed() < Duration::from_secs(4),
                "nothing appended"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(child.try_wait().unwrap().is_none(), "the writer committed");
        child.kill().unwrap();
        child.wait().unwrap();
        reader.execute_batch("COMMIT;").unwrap();
    }
}

#[test]
fn import_killed_after_its_append_leaves_recorded_snapshots_readable_and_is_repeated() {
    let archive = Archive::new();
    let first = log("killed", &[("one", "first")]);
    let second = log("killed", &[("one", "first"), ("two", "second")]);
    let receipt = done(archive.import("log.jsonl", &first));
    assert_eq!(receipt[0]["stored"], "open");
    let container = archive.file("1.container");
    fs::write(archive.directory.path().join("log.jsonl"), &second).unwrap();
    let mut import = ac(&archive.store, &["conversations", "import", "codex"]);
    import.arg(archive.directory.path().join("log.jsonl"));
    archive.kill_before_commit(import, &container, second.len() as u64);
    assert_eq!(fs::read(&container).unwrap(), second);
    let recorded: (i64, i64) = archive
        .database()
        .query_row(
            "SELECT (SELECT length FROM containers), (SELECT count(*) FROM stored_snapshots)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(recorded, (first.len() as i64, 1));
    let torn = &second[..first.len() + 7];
    fs::write(&container, torn).unwrap();
    let checked = done(archive.migrate("--check"));
    assert_eq!(checked["snapshots"]["verified_from_containers"], 1);
    assert_eq!(checked["container_bytes"], first.len());
    assert_eq!(checked["container_file_bytes"], torn.len());
    let repeated = done(archive.import("log.jsonl", &second));
    assert_eq!(repeated[0]["stored"], "extend");
    assert_eq!(repeated[0]["added_bytes"], second.len() - torn.len());
    assert_eq!(
        (
            repeated[0]["inserted"].clone(),
            repeated[0]["replayed"].clone()
        ),
        (json!(1), json!(1))
    );
    assert_eq!(fs::read(&container).unwrap(), second);
    let checked = done(archive.migrate("--check"));
    assert_eq!(checked["snapshots"]["verified_from_containers"], 2);
    assert_eq!(checked["snapshots"]["failed"], json!([]));
}

#[test]
fn restored_database_never_replaces_or_overwrites_what_a_newer_one_recorded() {
    let archive = Archive::new();
    let database = archive.store.join("conversations.sqlite3");
    let saved = |name: &str| archive.directory.path().join(name);
    let a1 = log("a", &[("a-1", "one")]);
    let a2 = log("a", &[("a-1", "one"), ("a-2", "two")]);
    done(archive.import("a.jsonl", &a1));
    fs::copy(&database, saved("older")).unwrap();
    done(archive.import("a.jsonl", &a2));
    let b1 = log("b", &[("b-1", "other")]);
    assert_eq!(done(archive.import("b.jsonl", &b1))[0]["container"], 2);
    fs::copy(&database, saved("newer")).unwrap();

    fs::copy(saved("older"), &database).unwrap();
    let c1 = log("c", &[("c-1", "a source the older database never saw")]);
    let opened = done(archive.import("c.jsonl", &c1));
    assert_eq!(
        (opened[0]["stored"].clone(), opened[0]["container"].clone()),
        (json!("open"), json!(3))
    );
    assert_eq!(fs::read(archive.file("2.container")).unwrap(), b1);
    assert_eq!(
        done(archive.migrate("--check"))["other_files"],
        json!([{"name": "2.container", "bytes": b1.len()}])
    );

    let rewritten = log(
        "a",
        &[("a-1", "one"), ("a-9", "not what the newer one holds")],
    );
    let apart = archive.import("a.jsonl", &rewritten);
    assert!(String::from_utf8_lossy(&apart.stderr).contains("does not continue container 1"));
    let apart = done(apart);
    assert_eq!(
        (apart[0]["stored"].clone(), apart[0]["apart_from"].clone()),
        (json!("apart"), json!(1))
    );
    assert_eq!(fs::read(archive.file("1.container")).unwrap(), a2);
    let checked = done(archive.migrate("--check"));
    assert_eq!(checked["apart"], json!([[apart[0]["container"], 1]]));
    assert_eq!(checked["containers"], 3);

    fs::copy(saved("older"), &database).unwrap();
    let adopted = done(archive.import("a.jsonl", &a2));
    assert_eq!(
        (
            adopted[0]["stored"].clone(),
            adopted[0]["added_bytes"].clone()
        ),
        (json!("extend"), json!(0))
    );
    assert_eq!(fs::read(archive.file("1.container")).unwrap(), a2);
    let a3 = log("a", &[("a-1", "one"), ("a-2", "two"), ("a-3", "three")]);
    let grown = done(archive.import("a.jsonl", &a3));
    assert_eq!(grown[0]["added_bytes"], a3.len() - a2.len());

    fs::copy(saved("newer"), &database).unwrap();
    let newer = done(archive.migrate("--check"));
    assert_eq!(newer["snapshots"]["verified_from_containers"], 3);
    assert_eq!(newer["snapshots"]["failed"], json!([]));
}

#[test]
fn check_reads_back_snapshots_citations_and_originals_and_names_a_damaged_container() {
    let archive = Archive::new();
    let a1 = log("a", &[("a-1", "one")]);
    let a2 = log("a", &[("a-1", "one"), ("a-2", "two")]);
    let a3 = log("a", &[("a-1", "one"), ("a-2", "two"), ("a-3", "three")]);
    done(archive.import("a.jsonl", &a1));
    done(archive.import("a.jsonl", &a2));
    archive.make_original(&[&a1, &a2]);
    let stray = b"bytes that no snapshot row names\n";
    fs::write(archive.file(&format!("{}.jsonl", digest(stray))), stray).unwrap();
    let journal = Connection::open(archive.store.join("journal.sqlite3")).unwrap();
    journal
        .execute_batch("CREATE TABLE missions (id TEXT PRIMARY KEY, document TEXT NOT NULL);")
        .unwrap();
    let cited = json!({"revisions": [
        {"source": {"session": "a", "event": "a-1", "snapshot": digest(&a1)}},
        {"source": {"session": "ac.workspace", "event": "native", "snapshot": "f".repeat(64)}}]});
    journal
        .execute("INSERT INTO missions VALUES ('m', ?1)", [cited.to_string()])
        .unwrap();

    let before = done(archive.migrate("--check"));
    assert_eq!(before["original_files"], 3);
    assert_eq!(before["original_bytes"], a1.len() + a2.len() + stray.len());
    assert_eq!(before["snapshots"]["verified_from_originals"], 2);
    assert_eq!(before["journal"]["total"], 1);
    assert_eq!(before["journal"]["verified_from_originals"], 1);
    assert_eq!(
        before["unreferenced"],
        json!([{"digest": digest(stray), "bytes": stray.len(), "container": null}])
    );
    assert_eq!(
        before["citations"],
        json!([{"session": "a", "event": "a-1", "snapshot": digest(&a1)}])
    );

    let original = archive.file(&format!("{}.jsonl", digest(&a2)));
    let mut damaged = a2.clone();
    damaged[3] ^= 1;
    fs::write(&original, &damaged).unwrap();
    let checked = archive.migrate("--check");
    assert_eq!(checked.status.code(), Some(1));
    let checked: Value = serde_json::from_slice(&checked.stdout).unwrap();
    assert_eq!(checked["snapshots"]["failed"][0]["digest"], digest(&a2));
    let refused = archive.import("a.jsonl", &a3);
    assert!(String::from_utf8_lossy(&refused.stderr).contains("digest in its name"));
    assert!(!refused.status.success());
    fs::write(&original, &a2).unwrap();
    let grown = done(archive.import("a.jsonl", &a3));
    assert_eq!(grown[0]["stored"], "extend");
    let after = done(archive.migrate("--check"));
    assert_eq!(after["original_files"], 3);
    assert_eq!(after["snapshots"]["verified_from_containers"], 3);
    assert_eq!(after["stored"]["verified_from_containers"], 3);
    assert_eq!(after["journal"]["verified_from_containers"], 1);

    let container = archive.file("1.container");
    let mut flipped = a3.clone();
    flipped[3] ^= 1;
    for broken in [Some(&flipped[..]), Some(&a3[..5]), None] {
        match broken {
            Some(bytes) => fs::write(&container, bytes).unwrap(),
            None => fs::remove_file(&container).unwrap(),
        }
        let checked = archive.migrate("--check");
        assert_eq!(checked.status.code(), Some(1));
        let checked: Value = serde_json::from_slice(&checked.stdout).unwrap();
        let reason = checked["snapshots"]["failed"][0]["reason"]
            .as_str()
            .unwrap();
        assert!(reason.contains("1.container"), "{reason}");
        assert!(reason.contains("from a copy of `sources`"), "{reason}");
    }
    let mut late = a3.clone();
    late[a2.len() + 3] ^= 1;
    fs::write(&container, &late).unwrap();
    let checked = archive.migrate("--check");
    assert_eq!(checked.status.code(), Some(1));
    let checked: Value = serde_json::from_slice(&checked.stdout).unwrap();
    assert_eq!(checked["snapshots"]["verified_from_containers"], 2);
    assert_eq!(checked["snapshots"]["failed"][0]["digest"], digest(&a3));
    fs::write(&container, &a3).unwrap();
    done(archive.migrate("--check"));
    assert_eq!(archive.migrate("--apply").status.code(), Some(2));

    let (unnamed, bytes) = (digest(b"unnamed"), 7);
    fs::write(archive.file("2.container"), b"unnamed").unwrap();
    let db = archive.database();
    for sql in [
        "INSERT INTO containers (id, length, digest) VALUES (2, ?2, ?1)",
        "INSERT INTO stored_snapshots (digest, container, length) VALUES (?1, 2, ?2)",
    ] {
        db.execute(sql, rusqlite::params![unnamed, bytes]).unwrap();
    }
    fs::write(archive.file(&format!("{unnamed}.jsonl")), b"unnamed").unwrap();
    let checked = done(archive.migrate("--check"));
    let listed = json!({"digest": unnamed, "bytes": bytes, "container": 2});
    assert!(
        checked["unreferenced"]
            .as_array()
            .unwrap()
            .contains(&listed)
    );
    fs::write(archive.file("2.container"), b"damaged").unwrap();
    let checked = archive.migrate("--check");
    assert_eq!(checked.status.code(), Some(1));
    let checked: Value = serde_json::from_slice(&checked.stdout).unwrap();
    assert_eq!(checked["snapshots"]["failed"], json!([]));
    assert_eq!(checked["stored"]["failed"][0]["digest"], unnamed);
}
