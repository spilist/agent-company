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
    command.arg(arguments[0]).arg(arguments[1]).arg(store);
    command.args(&arguments[2..]);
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
        ac(&self.store, &["conversations", "import-codex"])
            .arg(path)
            .output()
            .unwrap()
    }

    fn migrate(&self, option: &str) -> Output {
        ac(&self.store, &["conversations", "migrate-sources", option])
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
    fn make_original(&self, snapshots: &[&[u8]], drop_tables: bool) {
        let db = self.database();
        for bytes in snapshots {
            let name = digest(bytes);
            fs::write(self.file(&format!("{name}.jsonl")), bytes).unwrap();
            db.execute("DELETE FROM stored_snapshots WHERE digest = ?1", [&name])
                .unwrap();
        }
        if drop_tables {
            db.execute_batch("DROP TABLE stored_snapshots; DROP TABLE containers;")
                .unwrap();
            for entry in fs::read_dir(self.store.join("sources")).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_some_and(|kind| kind == "container") {
                    fs::remove_file(path).unwrap();
                }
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

    fn source_digest(&self, session: &str, event: &str, snapshot: &str) -> Output {
        ac(&self.store, &["workspace", "source-digest"])
            .args([session, event, snapshot])
            .output()
            .unwrap()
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
    let mut import = ac(&archive.store, &["conversations", "import-codex"]);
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
        done(archive.migrate("--check"))["other_files"][0]["name"],
        "2.container"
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
fn migration_builds_containers_keeps_originals_until_all_verify_and_survives_a_kill() {
    let archive = Archive::new();
    let a1 = log("a", &[("a-1", "one")]);
    let a2 = log("a", &[("a-1", "one"), ("a-2", "two")]);
    let a3 = log("a", &[("a-1", "one"), ("a-2", "two"), ("a-3", "three")]);
    let b1 = log("b", &[("b-1", "other")]);
    done(archive.import("a.jsonl", &a1));
    done(archive.import("a.jsonl", &a2));
    archive.make_original(&[&a1, &a2], true);
    let held = &a2[..a1.len() + 5];
    let stray = b"bytes that no snapshot row names\n";
    for bytes in [held, &stray[..]] {
        fs::write(archive.file(&format!("{}.jsonl", digest(bytes))), bytes).unwrap();
    }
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
    drop(journal);
    let originals = (a1.len() + a2.len() + held.len() + stray.len()) as u64;

    let before = done(archive.migrate("--check"));
    assert_eq!(before["original_files"], 4);
    assert_eq!(before["original_bytes"], originals);
    assert_eq!(before["snapshots"]["verified_from_originals"], 2);
    assert_eq!(before["journal"]["verified_from_originals"], 1);
    assert_eq!(before["unreferenced"].as_array().unwrap().len(), 2);
    assert_eq!(
        before["citations"],
        json!([{"session": "a", "event": "a-1", "snapshot": digest(&a1)}])
    );
    assert_eq!(
        (
            before["ready_to_drop"].clone(),
            before["would_free"].clone()
        ),
        (json!(false), json!(0))
    );
    let refused = archive.migrate("--drop-originals");
    assert_eq!(refused.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("Originals are kept"));
    assert_eq!(done(archive.migrate("--check"))["original_files"], 4);

    let extended = done(archive.import("b.jsonl", &b1));
    assert_eq!(
        (
            extended[0]["stored"].clone(),
            extended[0]["container"].clone()
        ),
        (json!("open"), json!(1))
    );
    archive.kill_before_commit(
        ac(
            &archive.store,
            &["conversations", "migrate-sources", "--apply"],
        ),
        &archive.file("2.container"),
        a2.len() as u64,
    );
    let interrupted = done(archive.migrate("--check"));
    assert_eq!(interrupted["containers"], 1);
    assert_eq!(interrupted["snapshots"]["failed"], json!([]));
    assert_eq!(interrupted["snapshots"]["verified_from_originals"], 2);
    assert_eq!(interrupted["other_files"][0]["name"], "2.container");

    let applied = done(archive.migrate("--apply"));
    assert_eq!(applied["migration_failures"], json!([]));
    assert_eq!(applied["containers"], 3);
    assert_eq!(
        applied["container_bytes"],
        b1.len() + a2.len() + stray.len()
    );
    assert_eq!(applied["container_file_bytes"], applied["container_bytes"]);
    assert_eq!(
        applied["other_files"],
        json!([{"name": "2.container", "bytes": a2.len()}])
    );
    assert_eq!(applied["snapshots"]["verified_from_containers"], 3);
    assert_eq!(
        applied["journal"],
        json!({"total": 1, "verified_from_containers": 1, "verified_from_originals": 0, "failed": []})
    );
    let mut unreferenced = vec![
        json!({"digest": digest(held), "bytes": held.len(), "container": 3}),
        json!({"digest": digest(stray), "bytes": stray.len(), "container": 4}),
    ];
    unreferenced.sort_by_key(|file| file["digest"].as_str().map(str::to_owned));
    assert_eq!(applied["unreferenced"], Value::Array(unreferenced));
    assert_eq!(
        (
            applied["ready_to_drop"].clone(),
            applied["would_free"].clone()
        ),
        (json!(true), json!(originals))
    );
    assert_eq!(applied["original_files"], 4);
    assert_eq!(done(archive.migrate("--apply"))["containers"], 3);
    let read = done(archive.source_digest("a", "a-1", &digest(&a1)));

    let grown = done(archive.import("a.jsonl", &a3));
    assert_eq!(
        (grown[0]["stored"].clone(), grown[0]["container"].clone()),
        (json!("extend"), json!(3))
    );
    assert_eq!(grown[0]["added_bytes"], a3.len() - a2.len());

    let dropped = done(archive.migrate("--drop-originals"));
    assert_eq!(dropped["freed"], originals);
    let mut left: Vec<_> = fs::read_dir(archive.store.join("sources"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(
        left,
        ["1.container", "2.container", "3.container", "4.container"]
    );
    assert_eq!(fs::read(archive.file("3.container")).unwrap(), a3);
    let after = done(archive.migrate("--check"));
    assert_eq!(after["original_files"], 0);
    assert_eq!(after["snapshots"]["verified_from_containers"], 4);
    assert_eq!(after["journal"]["verified_from_containers"], 1);
    assert_eq!(
        after["container_file_bytes"],
        b1.len() + a3.len() + stray.len()
    );
    assert_eq!(done(archive.source_digest("a", "a-1", &digest(&a1))), read);
    assert_eq!(done(archive.migrate("--drop-originals"))["freed"], 0);

    let rewritten = log(
        "a",
        &[
            ("a-1", "one"),
            ("a-9", "not what was there"),
            ("a-3", "three"),
        ],
    );
    let apart = archive.import("a.jsonl", &rewritten);
    assert!(
        String::from_utf8_lossy(&apart.stderr).contains("does not continue container 3"),
        "{}",
        String::from_utf8_lossy(&apart.stderr)
    );
    let apart = done(apart);
    assert_eq!(
        (apart[0]["stored"].clone(), apart[0]["apart_from"].clone()),
        (json!("apart"), json!(3))
    );
    let last = done(archive.migrate("--check"));
    assert_eq!(last["apart"], json!([[5, 3]]));
    assert_eq!(last["snapshots"]["verified_from_containers"], 5);
    assert_eq!(fs::read(archive.file("3.container")).unwrap(), a3);
    assert_eq!(last["stored"]["verified_from_containers"], 7);
    fs::write(
        archive.file("4.container"),
        b"bytes that no snapshot row namez\n",
    )
    .unwrap();
    let unnamed = rejected(archive.migrate("--check"));
    assert_eq!(unnamed["snapshots"]["failed"], json!([]));
    assert_eq!(unnamed["stored"]["failed"][0]["digest"], digest(stray));
}

fn rejected(output: Output) -> Value {
    assert_eq!(output.status.code(), Some(1));
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn migration_keeps_an_original_that_does_not_have_the_digest_in_its_name() {
    let archive = Archive::new();
    let a1 = log("a", &[("a-1", "one")]);
    let b1 = log("b", &[("b-1", "other")]);
    done(archive.import("a.jsonl", &a1));
    done(archive.import("b.jsonl", &b1));
    archive.make_original(&[&a1, &b1], true);
    let damaged = archive.file(&format!("{}.jsonl", digest(&a1)));
    fs::write(&damaged, b"damaged").unwrap();
    assert_eq!(
        rejected(archive.migrate("--check"))["snapshots"]["failed"][0]["digest"],
        digest(&a1)
    );
    let applied = rejected(archive.migrate("--apply"));
    assert_eq!(applied["ready_to_drop"], false);
    assert_eq!(applied["containers"], 1);
    assert_eq!(applied["snapshots"]["verified_from_containers"], 1);
    assert_eq!(applied["snapshots"]["failed"][0]["digest"], digest(&a1));
    assert!(
        applied["migration_failures"][0]
            .as_str()
            .unwrap()
            .contains("does not have the digest in its name")
    );
    assert_eq!(archive.migrate("--drop-originals").status.code(), Some(2));
    assert_eq!(fs::read(&damaged).unwrap(), b"damaged");
    fs::write(&damaged, &a1).unwrap();
    assert_eq!(done(archive.migrate("--apply"))["ready_to_drop"], true);
}

#[test]
fn damaged_container_is_named_and_rebuilt_from_an_original_that_still_verifies() {
    let archive = Archive::new();
    let a1 = log("a", &[("a-1", "one")]);
    let a2 = log("a", &[("a-1", "one"), ("a-2", "two")]);
    done(archive.import("a.jsonl", &a1));
    done(archive.import("a.jsonl", &a2));
    archive.make_original(&[&a1, &a2], true);
    assert_eq!(done(archive.migrate("--apply"))["ready_to_drop"], true);
    Connection::open(archive.store.join("journal.sqlite3"))
        .unwrap()
        .execute_batch("CREATE TABLE missions (id TEXT PRIMARY KEY);")
        .unwrap();
    let container = archive.file("1.container");
    let mut flipped = a2.clone();
    flipped[3] ^= 1;
    for broken in [Some(&flipped[..]), Some(&a2[..5]), None] {
        match broken {
            Some(bytes) => fs::write(&container, bytes).unwrap(),
            None => fs::remove_file(&container).unwrap(),
        }
        let checked = rejected(archive.migrate("--check"));
        let reason = checked["snapshots"]["failed"][0]["reason"]
            .as_str()
            .unwrap();
        assert!(reason.contains("1.container"), "{reason}");
        assert!(reason.contains("migrate-sources STORE --apply"), "{reason}");
        let refused = archive.migrate("--drop-originals");
        assert_eq!(refused.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&refused.stderr).contains("rebuilds a container"));
        let digested = archive.source_digest("a", "a-1", &digest(&a1));
        assert!(String::from_utf8_lossy(&digested.stderr).contains("1.container"));
        let rebuilt = done(archive.migrate("--apply"));
        assert_eq!(rebuilt["snapshots"]["verified_from_containers"], 2);
        assert_eq!(fs::read(&container).unwrap(), a2);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&container).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let a3 = log("a", &[("a-1", "one"), ("a-2", "two"), ("a-3", "three")]);
    assert_eq!(done(archive.import("a.jsonl", &a3))[0]["stored"], "extend");
    let mut early = a3.clone();
    early[3] ^= 1;
    fs::write(&container, &early).unwrap();
    assert_eq!(
        done(archive.migrate("--apply"))["snapshots"]["verified_from_containers"],
        3
    );
    let mut late = a3.clone();
    late[a2.len() + 3] ^= 1;
    late[3] ^= 1;
    fs::write(&container, &late).unwrap();
    let partly = rejected(archive.migrate("--apply"));
    assert!(
        partly["migration_failures"][0]
            .as_str()
            .unwrap()
            .contains(&format!("only to {} of {} bytes", a2.len(), a3.len()))
    );
    assert_eq!(partly["snapshots"]["verified_from_containers"], 2);
    fs::write(&container, &a3).unwrap();
    done(archive.migrate("--drop-originals"));
    fs::write(&container, &flipped).unwrap();
    let lost = rejected(archive.migrate("--apply"));
    assert!(
        lost["migration_failures"][0]
            .as_str()
            .unwrap()
            .contains("restore it from a copy")
    );
}
