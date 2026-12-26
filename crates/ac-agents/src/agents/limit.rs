use serde_json::Value;

const SIGNS: &[&str] = &[
    "usage limit reached",
    "usage limit exceeded",
    "hit your usage limit",
    "usage_limit_reached",
    "quota reached",
    "insufficient balance",
    "insufficient_balance",
];

pub fn refused(line: &str) -> bool {
    let Ok(event) = serde_json::from_str::<Value>(line) else {
        return false;
    };
    let message = match event["type"].as_str().or(event["event"].as_str()) {
        Some("rate_limit_event") => return event["rate_limit_info"]["status"] == "rejected",
        Some("turn.failed") => &event["error"]["message"],
        Some("error") => &event["message"],
        Some("message_end") if event["message"]["stopReason"] == "error" => {
            &event["message"]["errorMessage"]
        }
        Some("result") if event["result"]["status"] == "ERROR" => &event["result"]["error"],
        _ => return false,
    };
    let message = message.as_str().unwrap_or_default().to_ascii_lowercase();
    SIGNS.iter().any(|sign| message.contains(sign))
}

#[cfg(test)]
mod tests {
    use super::refused;
    use serde_json::json;

    #[test]
    fn only_a_turns_own_event_is_a_refusal() {
        let rejected = |status: &str| {
            json!({"type":"rate_limit_event","rate_limit_info":{"status":status,"resetsAt":99}})
                .to_string()
        };
        assert!(refused(&rejected("rejected")));
        assert!(!refused(&rejected("allowed_warning")));
        let agy = "5-hour third-party usage limit reached. Switch to Gemini models or wait for your limit to reset. Resets in 4h53m28s. (response may be truncated)";
        let whole = "Individual quota reached. Please upgrade your subscription to increase your limits. Resets in 24h0m24s. (response may be truncated)";
        for line in [
            json!({"type":"turn.failed","error":{"message":"You've hit your usage limit."}}),
            json!({"type":"error","message":"429 usage_limit_reached"}),
            json!({"event":"result","result":{"status":"ERROR","error":agy,"finished_reason":"error"}}),
            json!({"event":"result","result":{"status":"ERROR","error":whole,"finished_reason":"error"}}),
            json!({"type":"message_end","message":{"stopReason":"error","errorMessage":"insufficient_balance"}}),
        ] {
            assert!(refused(&line.to_string()), "{line}");
        }
        for line in [
            json!({"type":"user","message":"You've hit your usage limit."}),
            json!({"type":"error","message":"Selected model is at capacity."}),
            json!({"event":"result","result":{"status":"SUCCESS","response":agy}}),
        ] {
            assert!(!refused(&line.to_string()), "{line}");
        }
    }
}
