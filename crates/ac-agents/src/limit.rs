use serde_json::Value;

const UNDATED: u64 = 3600;

pub fn refused_until(line: &str, now: u64) -> Option<u64> {
    let event: Value = serde_json::from_str(line).ok()?;
    let message = match event["type"].as_str()? {
        "rate_limit_event" => {
            let info = &event["rate_limit_info"];
            return info["resetsAt"]
                .as_u64()
                .filter(|_| info["status"] == "rejected");
        }
        "turn.failed" => event["error"]["message"].as_str()?,
        "error" => event["message"].as_str()?,
        _ => return None,
    }
    .to_ascii_lowercase();
    [
        "usage limit reached",
        "usage limit exceeded",
        "hit your usage limit",
        "usage_limit_reached",
    ]
    .iter()
    .any(|sign| message.contains(sign))
    .then_some(now + UNDATED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_turns_own_refusal_names_a_reset() {
        let rejected = |status: &str| {
            json!({"type":"rate_limit_event","rate_limit_info":{"status":status,"resetsAt":99}})
                .to_string()
        };
        assert_eq!(refused_until(&rejected("rejected"), 7), Some(99));
        assert_eq!(refused_until(&rejected("allowed_warning"), 7), None);
        for line in [
            json!({"type":"turn.failed","error":{"message":"You've hit your usage limit."}}),
            json!({"type":"error","message":"429 usage_limit_reached"}),
        ] {
            let until = refused_until(&line.to_string(), 7);
            assert_eq!(until, Some(7 + UNDATED), "{line}");
        }
        for line in [
            json!({"type":"user","message":"You've hit your usage limit."}),
            json!({"type":"error","message":"Selected model is at capacity."}),
        ] {
            assert_eq!(refused_until(&line.to_string(), 7), None, "{line}");
        }
    }
}
