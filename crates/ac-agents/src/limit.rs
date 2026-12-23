use serde_json::Value;

pub fn refused(line: &str) -> bool {
    let Ok(event) = serde_json::from_str::<Value>(line) else {
        return false;
    };
    let message = match event["type"].as_str() {
        Some("rate_limit_event") => return event["rate_limit_info"]["status"] == "rejected",
        Some("turn.failed") => &event["error"]["message"],
        Some("error") => &event["message"],
        _ => return false,
    };
    let message = message.as_str().unwrap_or_default().to_ascii_lowercase();
    [
        "usage limit reached",
        "usage limit exceeded",
        "hit your usage limit",
        "usage_limit_reached",
    ]
    .iter()
    .any(|sign| message.contains(sign))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_turns_own_event_is_a_refusal() {
        let rejected = |status: &str| {
            json!({"type":"rate_limit_event","rate_limit_info":{"status":status,"resetsAt":99}})
                .to_string()
        };
        assert!(refused(&rejected("rejected")));
        assert!(!refused(&rejected("allowed_warning")));
        for line in [
            json!({"type":"turn.failed","error":{"message":"You've hit your usage limit."}}),
            json!({"type":"error","message":"429 usage_limit_reached"}),
        ] {
            assert!(refused(&line.to_string()), "{line}");
        }
        for line in [
            json!({"type":"user","message":"You've hit your usage limit."}),
            json!({"type":"error","message":"Selected model is at capacity."}),
        ] {
            assert!(!refused(&line.to_string()), "{line}");
        }
    }
}
