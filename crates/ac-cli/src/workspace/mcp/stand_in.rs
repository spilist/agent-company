use super::{Result, Value, json, relay};

pub(super) fn request(thread: &str, state: &Value, tool: &str, args: &Value) -> Result<Value> {
    let wake = json!({"comment":args["comment"],"digest":args["digest"],"attempt":args["attempt"]});
    let wake_key = relay::request_key(thread, "wake", wake)?;
    let key = if tool == "wake" {
        wake_key.clone()
    } else {
        relay::request_key(thread, tool, args.clone())?
    };
    let command = match tool {
        "wake" => json!({"operation":"wake","thread":thread,
            "comment":args["comment"],"digest":args["digest"]}),
        "open_work" => {
            let revision: u64 = args["mission_revision"]
                .as_str()
                .and_then(|s| s.parse().ok())
                .ok_or("mission_revision must be a nonnegative integer")?;
            let basis = state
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
        _ => return Err("Unknown stand-in tool".into()),
    };
    Ok(json!({"key":key, "command":command}))
}
