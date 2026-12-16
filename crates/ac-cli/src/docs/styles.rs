use regex::Regex;
use std::collections::HashSet;

#[derive(serde::Deserialize)]
struct Style(String, usize, String, String, Option<String>, bool);

pub(super) fn check() -> Result<bool, Box<dyn std::error::Error>> {
    let styles: Vec<Style> = serde_json::from_reader(std::io::stdin().lock())?;
    let failed = failures(&styles)?;
    for line in &failed {
        eprintln!("{line}");
    }
    Ok(failed.is_empty())
}

fn failures(styles: &[Style]) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let shared = "src/tokens.css";
    let tokens: HashSet<_> = styles
        .iter()
        .filter(|s| s.0 == shared && s.3.starts_with("--"))
        .map(|s| s.3.as_str())
        .collect();
    if tokens.is_empty() {
        return Err("missing shared CSS tokens".into());
    }
    let width = Regex::new(r"^(?:min-|max-)?(?:width|inline-size)$")?;
    let paint = Regex::new(r"^background(?:-|$)")?;
    let space = Regex::new(r"^(?:(?:margin|padding)(?:-|$)|(?:(?:grid-)?(?:row-|column-)?)gap$)")?;
    let neg = Regex::new(r"calc\(-1 \* (var\(--[a-zA-Z0-9_-]+\))\)")?;
    let sizes = Regex::new(r"^--(?:width-|tap$)")?;
    let colors = Regex::new(r"^--(?:bg|row|surface|surface-hi|need-bg|fg|page|on|termbg)$")?;
    let gaps = Regex::new(r"^--(?:g[0-9]+$|space-|sl$|sr$|width-rail$)")?;
    let var = Regex::new(r"^var\((--[a-zA-Z0-9_-]+)\)$")?;
    let token = |v: &str, role: &Regex| {
        var.captures(v)
            .is_some_and(|c| tokens.contains(&c[1]) && role.is_match(&c[1]))
    };
    let mut failed = vec![];
    for Style(file, line, source, name, value, inline) in styles {
        if file == shared {
            continue;
        }
        let prop = name.to_lowercase();
        let v = value.as_deref().unwrap_or("");
        let allowed = if *inline || tokens.contains(prop.as_str()) {
            false
        } else if width.is_match(&prop) {
            matches!(v, "0" | "auto" | "100%" | "100vw" | "none" | "max-content")
                || token(v, &sizes)
        } else if paint.is_match(&prop) {
            matches!(v, "none" | "transparent") || token(v, &colors)
        } else if space.is_match(&prop) {
            !v.is_empty()
                && neg
                    .replace_all(v, "$1")
                    .split_whitespace()
                    .all(|part| matches!(part, "0" | "auto") || token(part, &gaps))
        } else {
            true
        };
        if !allowed {
            failed.push(format!(
                "{file}:{line} use shared rules from tokens.css for {source}"
            ));
        }
    }
    Ok(failed)
}

#[test]
fn style_rows_match_the_shared_token_rules() {
    let row = |name: &str, value: Option<&str>, inline: bool| {
        serde_json::json!(["src/A.svelte", 1, name, name, value, inline])
    };
    let token = |name: &str| serde_json::json!(["src/tokens.css", 1, name, name, "0", false]);
    let mut rows = vec![token("--bg"), token("--g1"), token("--width-rail")];
    let refused = [
        row("width", None, false),
        row("--bg", None, false),
        row("style", Some("width: 1px"), true),
        row("width", Some("10px"), false),
        row("margin", Some("var(--bg)"), false),
        row("background", Some("var(--g1)"), false),
        row("gap", Some(""), false),
        row("--bg", Some("red"), false),
        row("padding", Some("var(--g9)"), false),
    ];
    let allowed = [
        row("color", None, false),
        row("Width", Some("auto"), false),
        row("margin", Some("0 calc(-1 * var(--g1))"), false),
        row("background", Some("var(--bg)"), false),
        row("max-inline-size", Some("var(--width-rail)"), false),
    ];
    rows.extend(refused.iter().cloned());
    rows.extend(allowed.iter().cloned());
    let styles: Vec<Style> = serde_json::from_value(rows.into()).unwrap();
    assert_eq!(failures(&styles).unwrap().len(), refused.len());
    let styles: Vec<Style> = serde_json::from_value(allowed.to_vec().into()).unwrap();
    assert!(
        failures(&styles).is_err(),
        "rows without tokens.css must not pass"
    );
}
