use super::*;
use std::{fs, io::Write};

#[test]
fn account_samples_survive_reopening_and_never_span_a_reset() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let now = machines::now();
    let reset = now / 1000 + 3600;
    let collect = |at: u64, remaining: u64, end: u64| {
        sample(
            root,
            &json!({"accounts":[
                {"provider":"codex","id":"private-one","updated_at":at,"windows":[{"label":"7d","remaining":remaining,"resets_at":end}]},
                {"provider":"codex","id":"private-two","updated_at":at,"windows":[{"label":"7d","remaining":90,"resets_at":null}]},
                {"provider":"claude","id":"private-error","updated_at":at,"error":"failed","windows":[{"label":"7d","remaining":0,"resets_at":end}]}
            ]}),
            now,
        )
    };
    collect(now - 4000, 52, reset)?;
    collect(now - 2000, 50, reset)?;
    collect(now - 2000, 5, reset)?;
    collect(now - 3000, 1, reset + 1)?;
    let rows = weekly(&database(root)?, now - 5000, now)?;
    assert_eq!(rows.len(), 2);
    assert!(!json!(rows).to_string().contains("private"));
    assert!(rows.iter().any(|r| r["used"] == 50.0 && r["delta"] == 2.0));
    assert!(
        rows.iter()
            .any(|r| r["used"] == 10.0 && r["delta"].is_null())
    );
    collect(now, 99, reset + 604800)?;
    assert!(
        weekly(&database(root)?, now - 5000, now)?
            .iter()
            .all(|r| r["delta"].is_null())
    );
    Ok(())
}

#[test]
fn registered_sources_replay_and_partial_tail() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let journal = storage::database(&root.join("journal.sqlite3"))?;
    journal.execute_batch(r#"
        CREATE TABLE tasks(id,document); CREATE TABLE workspace_sessions(id,document);
        CREATE TABLE workspace_grants(session,document);
        CREATE TABLE workspace_commissions(session,document,role);
        INSERT INTO workspace_sessions VALUES
          ('leader','{"engine":"codex","provider_session":"parent"}'),
          ('copy','{"engine":"codex","provider_session":"parent"}'),
          ('registered','{"engine":"codex","provider_session":"child"}'),
          ('worker','{"engine":"claude","provider_session":"worker"}'),
          ('remote','{"engine":"claude","provider_session":"absent"}'),
          ('other','{"engine":"opencode","provider_session":"open"}');
        INSERT INTO workspace_commissions VALUES('leader','{}','main');
        INSERT INTO workspace_grants VALUES ('worker','{"capabilities":["work"]}'),('registered','{"capabilities":["work"]}');
    "#)?;
    fs::create_dir(root.join(".codex"))?;
    let threads = storage::database(&root.join(".codex/state_5.sqlite"))?;
    threads.execute_batch(
        "CREATE TABLE threads(id,rollout_path);
      CREATE TABLE thread_spawn_edges(parent_thread_id,child_thread_id);
      INSERT INTO thread_spawn_edges VALUES ('parent','child');",
    )?;
    let stamp =
        time::OffsetDateTime::now_utc().format(&time::format_description::well_known::Rfc3339)?;
    let count = |input: u64| json!({"timestamp":stamp,"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":input,"cached_input_tokens":60,"cache_write_input_tokens":10,"output_tokens":7}}}});
    for id in ["parent", "child"] {
        let path = root.join(id);
        threads.execute(
            "INSERT INTO threads VALUES(?,?)",
            params![id, path.to_str()],
        )?;
        fs::write(
            path,
            format!(
                "{}\n{}\n{}\n",
                json!({"type":"session_meta","payload":{"id":id,"model_provider":"openai"}}),
                json!({"type":"turn_context","payload":{"model":"a"}}),
                count(100)
            ),
        )?;
    }
    let project = root.join(".claude/projects/test");
    fs::create_dir_all(&project)?;
    let claude = |output: u64| json!({"timestamp":stamp,"sessionId":"worker","requestId":"private","type":"assistant","message":{"id":"private","content":"private","model":"b","usage":{"input_tokens":2,"cache_read_input_tokens":5,"cache_creation_input_tokens":3,"output_tokens":output}}});
    fs::write(
        project.join("worker.jsonl"),
        format!("{}\n{}\n", claude(1), claude(9)),
    )?;
    let open = root.join(".local/share/opencode");
    fs::create_dir_all(&open)?;
    let messages = storage::database(&open.join("opencode.db"))?;
    messages.execute_batch("CREATE TABLE session(id,parent_id);INSERT INTO session VALUES('open',NULL); CREATE TABLE message(id,session_id,time_updated,data);")?;
    messages.execute("INSERT INTO message VALUES('private','open',?,?)",params![machines::now() as i64,json!({"role":"assistant","providerID":"test","modelID":"c","tokens":{"input":3,"output":4}}).to_string()])?;
    let read = || summarize(root, root, 24);
    let initial = read()?;
    assert_eq!(initial["coverage"]["claude"], json!([2, 1, 0]));
    assert!(!initial.to_string().contains("private"));
    let mut log = fs::OpenOptions::new()
        .append(true)
        .open(root.join("parent"))?;
    write!(
        log,
        "{}\n{}\n{}\n{}",
        count(140),
        count(100),
        count(140),
        count(150)
    )?;
    let current = read()?;
    let groups = current["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 4);
    let role = |name: &str| groups.iter().find(|g| g["role"] == name).unwrap();
    assert_eq!(role("main")["input"], 70);
    assert_eq!(role("main")["noncached"], 80);
    assert_eq!(role("subagent")["input"], 30);
    assert_eq!(role("worker")["output"], 9);
    assert_eq!(role("worker")["noncached"], 5);
    assert!(role("unknown")["write"].is_null());
    assert_eq!(read()?["groups"], current["groups"]);
    writeln!(log)?;
    assert_eq!(read()?["groups"][0]["input"], 80);
    Ok(())
}

#[test]
fn observed_overlord_response_reaches_the_report_without_identifiers() -> Result<()> {
    use std::io::{BufRead, BufReader};
    let root = tempfile::tempdir()?;
    let journal = storage::database(&root.path().join("journal.sqlite3"))?;
    journal.execute_batch(
        "CREATE TABLE workspace_sessions(id,document);
        CREATE TABLE workspace_grants(session,document);
        CREATE TABLE workspace_commissions(session,document,role);
        CREATE TABLE tasks(id,document);",
    )?;
    let server = std::net::TcpListener::bind("127.0.0.1:0")?;
    let url = format!("http://{}", server.local_addr()?);
    let now = machines::now();
    let handle = std::thread::spawn(move || {
        for (at, remaining) in [(now - 2000, 52), (now - 1000, 50)] {
            let (mut stream, _) = server.accept().unwrap();
            let mut input = BufReader::new(&stream).lines();
            assert_eq!(input.next().unwrap().unwrap(), "GET /api/quotas HTTP/1.1");
            for line in input {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            let data=json!({"accounts":[{"provider":"codex","id":"private-account",
                "updated_at":at,"windows":[{"label":"7d","remaining":remaining,"resets_at":now/1000+3600}]}]}).to_string();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                data.len(),
                data
            )
            .unwrap();
        }
    });
    report(root.path(), 1, Some(&url))?;
    let result = report(root.path(), 1, Some(&url))?;
    handle.join().unwrap();
    assert_eq!(result["weekly"][0]["delta"], 2.0);
    assert!(!result.to_string().contains("private-account"));
    Ok(())
}
