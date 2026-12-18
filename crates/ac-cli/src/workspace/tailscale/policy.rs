use super::{AclEffect, Effect, Result};
use serde_json::{Value, json};

pub const APPROVE: &str = "적용";
pub const LATER: &str = "나중에";
pub const DONE: &str = "했다";

pub fn validate_source(source: &str) -> Result<()> {
    if source.is_empty()
        || source.len() > 128
        || source.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("SOURCE must be one nonblank Tailscale selector without whitespace".into());
    }
    Ok(())
}

pub fn validate_service(service: &str) -> Result<()> {
    let Some(name) = service.strip_prefix("svc:") else {
        return Err(
            "SERVICE must be a Tailscale Service name svc:<name>, not a device name or IP".into(),
        );
    };
    if name.is_empty()
        || name.len() > 64
        || name.starts_with('-')
        || name.ends_with('-')
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err("SERVICE must match svc:[a-z0-9-] with no leading or trailing dash".into());
    }
    Ok(())
}

pub fn validate_port(port: u16) -> Result<()> {
    if port == 0 {
        return Err("PORT must be between 1 and 65535".into());
    }
    Ok(())
}

pub fn validate_etag(etag: &str) -> Result<()> {
    if etag.is_empty() || etag.len() > 512 || etag.chars().any(char::is_control) {
        return Err("Tailscale ETag must be one nonblank line of at most 512 bytes".into());
    }
    Ok(())
}

pub fn validate_effect(effect: &Effect) -> Result<()> {
    match effect {
        Effect::Acl(effect) => {
            validate_source(&effect.source)?;
            validate_service(&effect.service)?;
            validate_port(effect.port)?;
            validate_etag(&effect.base_etag)
        }
        Effect::Setup(effect) => {
            validate_source(&effect.source)?;
            validate_service(&effect.service)?;
            validate_port(effect.port)
        }
    }
}

pub fn tailnet(suffix: &str) -> Result<&str> {
    if suffix.is_empty()
        || suffix.len() > 253
        || suffix.starts_with('.')
        || suffix.ends_with('.')
        || !suffix
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
    {
        return Err("TAILNET must be a MagicDNS suffix as printed by tailscale status".into());
    }
    Ok(suffix)
}

pub fn url(service: &str, port: u16, suffix: &str) -> Result<String> {
    validate_service(service)?;
    validate_port(port)?;
    let suffix = tailnet(suffix)?;
    let name = service.trim_start_matches("svc:");
    Ok(format!("https://{name}.{suffix}:{port}/mcp"))
}

pub struct Planned {
    pub policy: Value,
    pub changed: bool,
    pub diff: String,
}

fn covers(grant: &Value, effect: &AclEffect, port: &str) -> bool {
    let has = |field: &str, value: &str| {
        grant
            .get(field)
            .and_then(Value::as_array)
            .is_some_and(|items| items.iter().any(|item| item.as_str() == Some(value)))
    };
    let ip = grant
        .get("ip")
        .and_then(Value::as_array)
        .is_some_and(|items| {
            items.iter().any(|item| {
                let text = item.as_str().unwrap_or_default();
                text == port || text == "*" || text == effect.port.to_string()
            })
        });
    has("src", &effect.source) && has("dst", &effect.service) && ip
}

pub fn plan(policy: &Value, effect: &AclEffect) -> Result<Planned> {
    validate_effect(&Effect::Acl(effect.clone()))?;
    let base = policy;
    let mut desired = policy.clone();
    let object = desired
        .as_object_mut()
        .ok_or("Tailscale policy must be a JSON object")?;
    let port = format!("tcp:{}", effect.port);
    if let Some(grants) = object.get("grants") {
        let grants = grants
            .as_array()
            .ok_or("Tailscale policy grants must be an array; refusing to replace it")?;
        if grants.iter().any(|grant| covers(grant, effect, &port)) {
            return Ok(Planned {
                policy: desired,
                changed: false,
                diff: String::new(),
            });
        }
    }
    if !object.contains_key("grants") {
        object.insert("grants".into(), json!([]));
    }
    let grants = object
        .get_mut("grants")
        .and_then(Value::as_array_mut)
        .ok_or("Tailscale policy grants must be an array; refusing to replace it")?;
    grants.push(json!({
        "src": [effect.source],
        "dst": [effect.service],
        "ip": [port],
    }));
    let diff = line_diff(&pretty(base)?, &pretty(&desired)?);
    Ok(Planned {
        policy: desired,
        changed: true,
        diff,
    })
}

pub fn pretty(value: &Value) -> Result<String> {
    Ok(serde_json::to_string_pretty(value)?)
}

pub fn line_diff(old: &str, new: &str) -> String {
    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();
    let prefix = old_lines
        .iter()
        .zip(&new_lines)
        .take_while(|(left, right)| left == right)
        .count();
    let old_tail = old_lines.len() - prefix;
    let new_tail = new_lines.len() - prefix;
    let suffix = old_lines[prefix..]
        .iter()
        .rev()
        .zip(new_lines[prefix..].iter().rev())
        .take_while(|(left, right)| left == right)
        .count()
        .min(old_tail.min(new_tail));
    let mut out = String::new();
    for line in &old_lines[prefix..old_lines.len() - suffix] {
        out.push('-');
        out.push_str(line);
        out.push('\n');
    }
    for line in &new_lines[prefix..new_lines.len() - suffix] {
        out.push('+');
        out.push_str(line);
        out.push('\n');
    }
    if out.is_empty() {
        out.push_str("(no line changes)\n");
    }
    out
}

pub fn approved_choice(
    effect: &Effect,
    respondent: &str,
    answer_actor: &str,
    recognition: Option<&str>,
    answer_body: &str,
) -> bool {
    let choice = recognition.unwrap_or_else(|| answer_body.trim());
    respondent == "commander"
        && answer_actor == "commander"
        && choice.trim()
            == match effect {
                Effect::Acl(_) => APPROVE,
                Effect::Setup(_) => DONE,
            }
}

pub fn validate_question_effect(
    effect: &Effect,
    respondent: &str,
    options: &[String],
) -> Result<()> {
    validate_effect(effect)?;
    if respondent != "commander" {
        return Err("Only a question to the commander may carry a Tailscale effect".into());
    }
    let required = match effect {
        Effect::Acl(_) => APPROVE,
        Effect::Setup(_) => DONE,
    };
    if !options.iter().any(|option| option == required) {
        return Err(format!("A Tailscale question must offer the exact option {required}").into());
    }
    Ok(())
}
