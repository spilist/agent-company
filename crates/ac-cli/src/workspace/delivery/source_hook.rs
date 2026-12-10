use ac_agents::Hook;
use serde_json::{Value, json};
use std::path::Path;

// These values are locators supplied by the provider hook, not authenticated source receipts.
// The receiver must validate the registered session, archive bytes and transcript ancestry.
pub(super) fn source_carrier(hook: &Hook, event: &Value) -> Option<String> {
    if event["tool_name"] != "Bash" {
        return None;
    }
    let tool = event["tool_use_id"].as_str()?;
    let transcript = hook.transcript.as_deref()?;
    if tool.is_empty()
        || tool.len() > 256
        || transcript.len() > 4096
        || !Path::new(transcript).is_absolute()
        || hook.session.is_empty()
    {
        return None;
    }
    let mut input = event["tool_input"].as_object()?.clone();
    let command = input.get("command")?.as_str()?;
    let quote = |s: &str| format!("'{}'", s.replace('\'', "'\"'\"'"));
    let prefix = format!(
        "export AC_SOURCE_SESSION={} AC_SOURCE_TOOL_ID={} AC_SOURCE_TRANSCRIPT={}\n",
        quote(&hook.session),
        quote(tool),
        quote(transcript)
    );
    input.insert("command".into(), json!(format!("{prefix}{command}")));
    Some(format!(
        "{}\n",
        json!({"hookSpecificOutput":{
            "hookEventName":"PreToolUse", "updatedInput":input
        }})
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn carrier_quotes_locators_and_preserves_the_original_tool_input() {
        let hook = Hook {
            moment: ac_agents::Moment::PreTool,
            session: "session".into(),
            turn: "turn".into(),
            prompt: None,
            transcript: Some("/a'b/log".into()),
            subagent: false,
        };
        let event = json!({"tool_name":"Bash","tool_use_id":"tool-1", "tool_input":{"command":"printf ok", "description":"test"}});
        let output: Value = serde_json::from_str(&source_carrier(&hook, &event).unwrap()).unwrap();
        let input = &output["hookSpecificOutput"]["updatedInput"];
        assert_eq!(input["description"], "test");
        let command = input["command"].as_str().unwrap();
        assert!(command.contains("AC_SOURCE_TRANSCRIPT='/a'\"'\"'b/log'"));
        assert!(command.ends_with("\nprintf ok"));
        let inspect = json!({"tool_name":"Bash","tool_use_id":"tool-1", "tool_input":{"command":"printf %s \"$AC_SOURCE_TRANSCRIPT\""}});
        let wrapped: Value =
            serde_json::from_str(&source_carrier(&hook, &inspect).unwrap()).unwrap();
        let output = Command::new("sh")
            .arg("-c")
            .arg(
                wrapped["hookSpecificOutput"]["updatedInput"]["command"]
                    .as_str()
                    .unwrap(),
            )
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, b"/a'b/log");
        assert!(source_carrier(&hook, &json!({"tool_name":"Read"})).is_none());
    }
}
