use super::render::Rules;

type Result<T> = super::super::Result<T>;

pub(super) fn consumer_presence_changed(before: &Rules, after: &Rules, name: &str) -> bool {
    if !name.starts_with("generated-output::consumers::consumer_") {
        return false;
    }
    let string = |rules: &Rules| {
        rules
            .get(name)
            .and_then(|rows| rows.values().next())
            .is_some_and(|(_, result)| result.is_string())
    };
    !(string(before) && string(after))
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
