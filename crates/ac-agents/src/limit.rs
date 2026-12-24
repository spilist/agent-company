use serde_json::Value;

pub fn refused(cli: &str, line: &str) -> bool {
    let Ok(event) = serde_json::from_str::<Value>(line) else {
        return false;
    };
    let Some(spec) = crate::worker::turn(cli) else {
        return false;
    };
    let message = match event["type"].as_str() {
        Some("rate_limit_event") => return event["rate_limit_info"]["status"] == "rejected",
        Some("turn.failed") => event["error"]["message"].as_str(),
        Some("error") => event["message"]
            .as_str()
            .or_else(|| event["error"]["message"].as_str()),
        Some("message_end") if event["message"]["stopReason"] == "error" => {
            event["message"]["errorMessage"].as_str()
        }
        _ => return false,
    };
    let message = message.unwrap_or_default().to_ascii_lowercase();
    spec.refused.iter().any(|sign| message.contains(sign))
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
        assert!(refused("claude", &rejected("rejected")));
        assert!(!refused("claude", &rejected("allowed_warning")));
        for (cli, line) in [
            (
                "codex",
                json!({"type":"turn.failed","error":{"message":"You've hit your usage limit."}}),
            ),
            (
                "claude",
                json!({"type":"error","message":"429 usage_limit_reached"}),
            ),
            (
                "agy",
                json!({"type":"error","message":"RESOURCE_EXHAUSTED (code 429): 5-hour third-party usage limit reached. Resets in 4h53m28s"}),
            ),
            (
                "pi",
                json!({"type":"message_end","message":{"role":"assistant","stopReason":"error","errorMessage":"insufficient_balance"}}),
            ),
        ] {
            assert!(refused(cli, &line.to_string()), "{cli}: {line}");
        }
        for (cli, line) in [
            (
                "codex",
                json!({"type":"user","message":"You've hit your usage limit."}),
            ),
            (
                "claude",
                json!({"type":"error","message":"Selected model is at capacity."}),
            ),
            (
                "agy",
                json!({"type":"error","message":"insufficient_balance"}),
            ),
            (
                "pi",
                json!({"type":"message_end","message":{"role":"assistant","stopReason":"stop","errorMessage":"insufficient_balance"}}),
            ),
        ] {
            assert!(!refused(cli, &line.to_string()), "{cli}: {line}");
        }
    }
}
