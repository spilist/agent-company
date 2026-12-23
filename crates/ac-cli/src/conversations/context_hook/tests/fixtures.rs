use super::*;

pub(super) fn reply(text: &str) -> String {
    json!({"type":"response_item", "payload":{"type":"message", "role":"assistant", "content":[{"type":"output_text", "text":text}]}}).to_string() + "\n"
}

pub(super) fn input(text: &str, provenance: &str) -> String {
    let mut row = json!({"type":"response_item", "payload":{"type":"message", "role":"user", "content":[{"type":"input_text", "text":text}]}});
    if provenance != "unknown" {
        row["payload"]["internal_chat_message_metadata_passthrough"]["content_item_metadata"] =
            json!([{"provenance":{"type":provenance}}]);
    }
    row.to_string() + "\n"
}

pub(super) fn env<'a>(state: &'a Path, codex: &'a Path) -> Env<'a> {
    Env {
        state,
        vars: [("CODEX_HOME".into(), codex.into())].into(),
        checkout: "/checkout",
        now: 7_200,
    }
}

pub(super) fn start(name: &str, session: &str, source: &str, env: &Env) -> String {
    let pushed = json!({"hook_event_name":"SessionStart", "source":source, "session_id":session});
    handle(&pushed, name, env).unwrap()
}

/// Records a prompt the way the hook of `name` receives it.
pub(super) fn submit(name: &str, session: &str, log: Option<&Path>, prompt: &str, env: &Env) {
    let pushed = json!({"hook_event_name":"UserPromptSubmit", "session_id":session, "turn_id":"t", "transcript_path":log, "prompt":prompt});
    assert_eq!(handle(&pushed, name, env).unwrap(), "{}\n");
}

/// The state database of Codex with one row for each `(session, rollout, checkout, source)`.
pub(super) fn threads(codex: &Path, rows: &[(&str, &Path, &str, &str)]) -> Connection {
    fs::create_dir_all(codex).unwrap();
    let db = Connection::open(codex.join("state_5.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE threads(id TEXT, rollout_path TEXT, cwd TEXT, source TEXT)")
        .unwrap();
    for (id, log, checkout, source) in rows {
        let row = params![id, log.to_str(), checkout, source];
        db.execute(
            "INSERT INTO threads VALUES (?1, ?2, ?3, nullif(?4, ''))",
            row,
        )
        .unwrap();
    }
    db
}

pub(super) fn handle(pushed: &Value, name: &str, env: &Env) -> Result<String> {
    let hook = (agent(name)?, ac_agents::hook(pushed)?).1;
    hook.map_or(Ok("{}\n".into()), |hook| {
        super::super::handle(&hook, name, env)
    })
}

pub(super) fn claude(kind: &str, id: &str, parent: &str, content: Value, extra: Value) -> String {
    let mut row = json!({"type":kind, "uuid":id, "parentUuid":parent, "isSidechain":false, "message":{"content":content}});
    for (key, value) in extra.as_object().into_iter().flatten() {
        row[key] = value.clone();
    }
    row.to_string() + "\n"
}

pub(super) fn bind(codex: &Path, log: &Path) -> Connection {
    threads(codex, &[("s", log, "", "")])
}
