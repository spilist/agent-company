use serde_json::Value;

use super::render::Rules;

type Result<T> = super::super::Result<T>;

fn consumer_name(name: &str) -> bool {
    name.starts_with("generated-output::consumers::consumer_")
}

fn consumer_result<'a>(rules: &'a Rules, name: &str) -> Option<&'a Value> {
    rules.get(name)?.values().next().map(|(_, result)| result)
}

fn consumer_source<'a>(rules: &'a Rules, name: &str) -> Option<&'a str> {
    consumer_result(rules, name)?.as_str()
}

fn consumer_absent(rules: &Rules, name: &str) -> bool {
    consumer_result(rules, name).is_some_and(Value::is_null)
}

pub(super) fn consumer_presence_changed(before: &Rules, after: &Rules, name: &str) -> bool {
    if !consumer_name(name) {
        return false;
    }
    !(consumer_source(before, name).is_some() && consumer_source(after, name).is_some())
}

pub(super) fn consumer_identical_move(before: &Rules, after: &Rules, name: &str) -> bool {
    if !consumer_name(name) {
        return false;
    }
    match (consumer_source(before, name), consumer_source(after, name)) {
        (Some(source), None) => {
            consumer_absent(after, name)
                && after.iter().any(|(other, _)| {
                    consumer_name(other)
                        && consumer_source(after, other) == Some(source)
                        && consumer_absent(before, other)
                })
        }
        (None, Some(source)) => {
            consumer_absent(before, name)
                && before.iter().any(|(other, _)| {
                    consumer_name(other)
                        && consumer_source(before, other) == Some(source)
                        && consumer_absent(after, other)
                })
        }
        _ => false,
    }
}

pub(super) fn validate_tla_shells(before: &Rules, after: &Rules) -> Result<()> {
    for name in before
        .keys()
        .chain(after.keys())
        .filter(|name| name.ends_with("::tla"))
    {
        let Some(old) = shell(name, before) else {
            continue;
        };
        let Some(new) = shell(name, after) else {
            continue;
        };
        if old != new {
            return Err(
                format!("Generated output {name} changed outside its sampled fragments").into(),
            );
        }
    }
    Ok(())
}

fn shell(name: &str, rules: &Rules) -> Option<String> {
    let assembled = rules
        .get(name)?
        .values()
        .find_map(|(_, result)| result.as_str())?;
    let prefix = format!("{name}_");
    let mut fragments = rules
        .iter()
        .filter(|(fragment, _)| fragment.starts_with(&prefix))
        .filter_map(|(fragment, rows)| {
            let text = rows.values().find_map(|(_, result)| result.as_str())?;
            (!text.is_empty()).then_some((fragment, text))
        })
        .collect::<Vec<_>>();
    fragments.sort_by_key(|(fragment, text)| (std::cmp::Reverse(text.len()), *fragment));
    let mut shell = assembled.to_owned();
    for (fragment, text) in fragments {
        shell = shell.replacen(text, &format!("\0{fragment}\0"), 1);
    }
    Some(shell)
}
