use super::{Result, Value, json, relay};

fn nonblank(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_str)
        .is_some_and(|text| !text.trim().is_empty())
}

pub(super) fn valid(tool: &str, fields: &[&str], args: &Value) -> bool {
    if tool == "assess" {
        valid_assess(args)
    } else if tool == "landing_review" {
        relay::valid(fields, args)
            && args["decision"]
                .as_str()
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .is_some_and(|decision| {
                    decision["review"].is_object()
                        && matches!(
                            decision["verdict"].as_str(),
                            Some("pass" | "blocker" | "unknown")
                        )
                })
    } else {
        relay::valid(fields, args)
    }
}

pub(super) fn schema(tool: &str, properties: &mut serde_json::Map<String, Value>) {
    if tool != "assess" {
        return;
    }
    properties.insert(
        "verdict".into(),
        json!({"type":"string","enum":["accept","reject"]}),
    );
    properties.insert(
        "evidence".into(),
        json!({
            "type":"array","minItems":1,
            "items":{
                "type":"object",
                "properties":{
                    "reference":{"type":"string","minLength":1},
                    "observation":{"type":"string","minLength":1}
                },
                "required":["reference","observation"],
                "additionalProperties":false
            }
        }),
    );
}

pub(super) fn valid_assess(args: &Value) -> bool {
    let Some(object) = args.as_object() else {
        return false;
    };
    object.len() == 5
        && ["task", "report", "verdict", "summary"]
            .iter()
            .all(|field| nonblank(object.get(*field)))
        && matches!(
            object.get("verdict").and_then(Value::as_str),
            Some("accept" | "reject")
        )
        && object
            .get("evidence")
            .and_then(Value::as_array)
            .is_some_and(|rows| {
                !rows.is_empty()
                    && rows.iter().all(|row| {
                        row.as_object().is_some_and(|row| {
                            row.len() == 2
                                && ["reference", "observation"]
                                    .iter()
                                    .all(|field| nonblank(row.get(*field)))
                        })
                    })
            })
}

fn assess_expected(
    thread: &str,
    state: &Value,
    target_state: &Value,
    args: &Value,
) -> Result<Value> {
    let task = args["task"]
        .as_str()
        .filter(|task| !task.trim().is_empty())
        .ok_or("Task is required")?;
    let linked = state["interpretations"].as_array().is_some_and(|rows| {
        rows.iter()
            .any(|row| row["kind"] == "work" && row["thread"] == thread && row["object"] == task)
    });
    if !linked {
        return Err("Task is not work made from this connected thread".into());
    }
    let expected = target_state["threads"]
        .as_array()
        .and_then(|rows| {
            rows.iter()
                .find(|row| row["target"]["kind"] == "task" && row["target"]["id"] == task)
        })
        .map(|row| &row["basis"]["task"]["expected"])
        .ok_or("Task basis unavailable; read status and retry")?;
    if !["mission_revision", "revision", "generation"]
        .iter()
        .all(|field| expected[*field].is_u64())
    {
        return Err("Task basis unavailable; read status and retry".into());
    }
    Ok(expected.clone())
}

pub(super) fn request(
    thread: &str,
    connected: &Value,
    state: &Value,
    target_state: Option<&Value>,
    tool: &str,
    args: &Value,
) -> Result<Value> {
    let wake = json!({"comment":args["comment"],"digest":args["digest"],"attempt":args["attempt"]});
    let wake_key = relay::request_key(thread, "wake", wake)?;
    let expected = if tool == "assess" {
        Some(assess_expected(
            thread,
            state,
            target_state.ok_or("Task basis unavailable")?,
            args,
        )?)
    } else {
        None
    };
    let identity = match &expected {
        Some(expected) => json!({"arguments":args,"expected":expected}),
        None if tool == "landing_review" => {
            json!({"report":args["report"],"attempt":args["attempt"]})
        }
        None => args.clone(),
    };
    let key = if tool == "wake" {
        wake_key.clone()
    } else {
        relay::request_key(thread, tool, identity)?
    };
    let command = match tool {
        "wake" => json!({"operation":"wake","thread":thread,
            "comment":args["comment"],"digest":args["digest"]}),
        "open_work" => {
            let revision: u64 = args["mission_revision"]
                .as_str()
                .and_then(|s| s.parse().ok())
                .ok_or("mission_revision must be a nonnegative integer")?;
            let basis = connected
                .get("basis")
                .ok_or("Connected thread basis unavailable")?;
            json!({"operation":"work","thread":thread,"basis":basis,
                "mission":args["mission"],"mission_revision":revision,
                "title":args["title"],"requirements":args["requirements"],
                "consumer":args["consumer"],"session":null,"repository":null,
                "in_reply_to":args["comment"],"wake_key":wake_key})
        }
        "hand_over" => json!({"operation":"comment","thread":thread,"body":args["body"],
            "in_reply_to":args["comment"],"reply_digest":args["digest"],
            "wake_key":wake_key,"outcome":"handed_over"}),
        "landing_review" => {
            if connected["target"]["kind"] != "task" || connected["target"]["id"] != thread {
                return Err("Landing review requires a connected task thread".into());
            }
            let body = args["decision"].as_str().ok_or("Decision required")?;
            json!({"operation":"comment","thread":thread,"report":args["report"],
                "landing_review":true,"body":body})
        }
        "assess" => json!({"operation":"assess","task":args["task"],
            "expected":expected.ok_or("Task basis unavailable")?,
            "report":args["report"],"verdict":args["verdict"],
            "summary":args["summary"],"evidence":args["evidence"]}),
        _ => return Err("Unknown stand-in tool".into()),
    };
    Ok(json!({"key":key, "command":command}))
}
