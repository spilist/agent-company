use serde_json::Value;

pub(super) fn rule_label(rule: &str) -> String {
    match rule {
        "workspace::judges" => "평가자 자리".into(),
        _ => rule.into(),
    }
}

pub(super) fn case_label(rule: &str, args: &[Value]) -> String {
    if rule == "workspace::judges" && args.len() == 4 && args.iter().all(|value| value.is_boolean())
    {
        return [
            if args[0].as_bool() == Some(true) {
                "소비자 본인"
            } else {
                "소비자 아님"
            },
            if args[1].as_bool() == Some(true) {
                "소비자의 메인 이력 있음"
            } else {
                "소비자의 메인 이력 없음"
            },
            if args[2].as_bool() == Some(true) {
                "평가자가 현재 메인"
            } else {
                "평가자가 현재 메인 아님"
            },
            if args[3].as_bool() == Some(true) {
                "평가자가 보고자"
            } else {
                "평가자가 보고자 아님"
            },
        ]
        .join(" · ");
    }
    args.iter().map(plain).collect::<Vec<_>>().join(", ")
}

pub(super) fn result_label(rule: &str, result: &Value) -> String {
    if rule == "workspace::judges"
        && let Some(value) = result.as_bool()
    {
        return if value {
            "평가 가능"
        } else {
            "평가 불가"
        }
        .into();
    }
    plain(result)
}

pub(super) fn plain(value: &Value) -> String {
    match value {
        Value::Bool(true) => "예".into(),
        Value::Bool(false) => "아니요".into(),
        Value::Null => "없음".into(),
        _ => value.to_string(),
    }
}

pub(super) fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace(['\r', '\n'], " ")
}
