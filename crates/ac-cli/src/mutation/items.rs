use super::{Result, output};
use serde::Serialize;
use std::{collections::BTreeMap, fs, process::Command};

#[derive(Clone, Serialize)]
pub(super) struct Rule {
    pub spec: &'static str,
    pub module: String,
    pub rule: String,
    pub file: String,
    pub test: String,
}

#[derive(Serialize)]
pub(super) struct Item {
    pub rule: Rule,
    pub kind: &'static str,
    pub name: String,
    mode: &'static str,
    pub start: usize,
    pub end: usize,
    pub mutated: String,
}

fn file(module: &str) -> Result<String> {
    let path = match module {
        "build" => return Ok("tools/xtask/generated.rs".into()),
        "docs" | "conversations" | "issues" | "company" | "journal" | "slots" | "workspace" => {
            format!("{module}/generated")
        }
        "board" | "delivery" | "wiki" | "worker" | "landing" | "duty" | "schedule" | "provider" => {
            format!("workspace/{module}/generated")
        }
        "origin" => "workspace/source_inventory/generated".into(),
        "rotation" => "workspace/worker/rotation_generated".into(),
        "promise" => "workspace/promise_generated".into(),
        "compose" => "workspace/drafts/generated".into(),
        "repository" => "workspace/repositories/generated".into(),
        _ => return Err(format!("no generated file for {module}").into()),
    };
    Ok(format!("crates/ac-cli/src/{path}.rs"))
}

const AUXILIARY: &[&str] = &[
    "provider",
    "delivery-manual",
    "workspace-manual",
    "board-source",
    "repository-source",
    "compose-source",
    "docs-manual",
    "generated-output",
];

const DUTY_BRIDGE: &[&str] = &[
    "duty_key",
    "key_allowed",
    "reserved_prefix",
    "key_prefix",
    "hidden_ranges",
];

pub(super) fn translated_rule(key: &str) -> Result<Option<(&str, &str)>> {
    let (module, rule) = key.split_once("::").ok_or("malformed rule")?;
    Ok(
        (!AUXILIARY.contains(&module) && !(module == "duty" && DUTY_BRIDGE.contains(&rule)))
            .then_some((module, rule)),
    )
}

pub(super) fn enumerate() -> Result<Vec<Rule>> {
    let mut rules = vec![];
    for spec in [
        "company",
        "conversations",
        "docs",
        "issues",
        "journal",
        "slots",
        "workspace/duty",
        "workspace/schedule",
    ] {
        let domain = if spec == "journal" {
            "workspace".to_owned()
        } else {
            spec.replace('/', "::")
        };
        let name = spec.rsplit('/').next().unwrap().trim_end_matches('s');
        let exe = format!("crates/ac-cli/src/{spec}/spec/.lake/build/bin/{name}spec");
        let cases: Vec<(String, serde::de::IgnoredAny)> =
            serde_json::from_slice(&output(Command::new(&exe).arg("cases"))?)?;
        if cases.is_empty() {
            return Err(format!("empty cases from {exe}").into());
        }
        for (key, _) in cases {
            let Some((module, rule)) = translated_rule(&key)? else {
                continue;
            };
            rules.push(Rule {
                spec,
                module: module.into(),
                rule: rule.into(),
                file: file(module)?,
                test: format!(
                    "{domain}::every_translated_rule_matches_its_lean_definition_on_every_sample"
                ),
            });
        }
    }
    rules.push(Rule {
        spec: "journal",
        module: "provider".into(),
        rule: "provider_kind".into(),
        file: file("provider")?,
        test: "workspace::provider::generated::provider_kind_refines_lean".into(),
    });
    Ok(rules)
}

fn changed(body: &str, at: usize, len: usize, replacement: &str) -> String {
    let mut result = body.to_owned();
    result.replace_range(at..at + len, replacement);
    result
}

fn comparison(body: &str) -> Option<String> {
    let word = |c: char| c.is_alphanumeric() || "_>".contains(c);
    for (i, c) in body.char_indices().filter(|(_, c)| matches!(c, '<' | '>')) {
        let prev = body[..i].chars().next_back().unwrap_or(' ');
        if c == '>' && "=-".contains(prev) {
            continue;
        }
        if body[i + 1..].starts_with('=') {
            return Some(changed(body, i, 2, if c == '>' { "<" } else { ">" }));
        }
        if word(prev) || c == '<' && ":(&{,|".contains(prev) {
            continue;
        }
        return Some(changed(body, i, 1, if c == '>' { "<=" } else { ">=" }));
    }
    None
}

fn logic(body: &str) -> Option<String> {
    let bytes = body.as_bytes();
    for (i, pair) in bytes.windows(2).enumerate() {
        if matches!(pair, b"&&" | b"||")
            && !(i > 0 && bytes[i - 1] == b'|')
            && bytes.get(i + 2) != Some(&b'|')
        {
            return Some(changed(body, i, 2, if pair == b"&&" { "||" } else { "&&" }));
        }
    }
    None
}

fn boolean(body: &str) -> Option<String> {
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    for (from, to) in [("true", "false"), ("false", "true")] {
        for (i, _) in body.match_indices(from) {
            if !body[..i].ends_with(ident) && !body[i + from.len()..].starts_with(ident) {
                return Some(changed(body, i, from.len(), to));
            }
        }
    }
    None
}

fn span(text: &str, name: &str) -> Option<(usize, usize)> {
    let signature = format!("pub fn {name}(");
    let pos = text.find(&signature)?;
    let start = pos + text[pos..].lines().next()?.find('{')?;
    let end = start + text[start..].find("\n}")? + 2;
    Some((start, end))
}

pub(super) fn build(rules: &[Rule], only: Option<&str>) -> Result<Vec<Item>> {
    let mut files = BTreeMap::new();
    let mut items = vec![];
    for rule in rules.iter().filter(|r| only.is_none_or(|n| r.rule == n)) {
        let name = &rule.rule;
        if !files.contains_key(&rule.file) {
            files.insert(&rule.file, fs::read_to_string(&rule.file)?);
        }
        let text = &files[&rule.file];
        let mut add = |kind, start, end, mutated: String| {
            items.push(Item {
                rule: rule.clone(),
                kind,
                name: format!("{}::{name}:{kind}", rule.module),
                mode: if kind == "dispatch" {
                    "dispatch"
                } else {
                    "body"
                },
                start,
                end,
                mutated,
            });
        };
        let Some((start, end)) = span(text, name) else {
            add(
                "span-error",
                0,
                0,
                format!("missing function body for {name}"),
            );
            continue;
        };
        let body = &text[start..end];
        for (kind, value) in [
            (
                "eq",
                body.contains("==").then(|| body.replacen("==", "!=", 1)),
            ),
            ("cmp", comparison(body)),
            ("logic", logic(body)),
            ("bool", boolean(body)),
        ] {
            if let Some(mutated) = value {
                add(kind, start, end, mutated)
            }
        }
        if rule.module != "provider" {
            let prefix = format!("\"{name}\" => ");
            if let Some(at) = text.find(&prefix) {
                let start = at + prefix.len();
                let line = text[start..].lines().next().unwrap_or_default();
                let arm = line
                    .strip_suffix(',')
                    .ok_or_else(|| format!("invalid dispatcher for {name}"))?;
                add(
                    "dispatch",
                    start,
                    start + arm.len(),
                    "serde_json::json!(null)".into(),
                );
            }
        }
    }
    Ok(items)
}
