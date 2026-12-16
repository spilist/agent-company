use regex::Regex;
use std::collections::HashSet;

#[derive(serde::Deserialize)]
struct Style(String, usize, String, String, Option<String>, bool);

pub(super) fn check() -> Result<bool, Box<dyn std::error::Error>> {
    let styles: Vec<Style> = serde_json::from_reader(std::io::stdin().lock())?;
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
    let mut ok = true;
    for Style(file, line, source, name, value, inline) in &styles {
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
            eprintln!("{file}:{line} use shared rules from tokens.css for {source}");
            ok = false
        }
    }
    Ok(ok)
}
