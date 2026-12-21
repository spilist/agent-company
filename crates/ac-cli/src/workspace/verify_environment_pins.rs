#![allow(dead_code)]

pub(crate) fn version_at_least(found: &str, required: &str) -> bool {
    let parse = |v: &str| -> Option<Vec<u64>> {
        v.trim_start_matches('v')
            .split('.')
            .map(|part| part.parse().ok())
            .collect()
    };
    match (parse(found), parse(required)) {
        (Some(mut a), Some(mut b)) => {
            let n = a.len().max(b.len());
            a.resize(n, 0);
            b.resize(n, 0);
            a >= b
        }
        _ => found == required,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pins {
    pub(crate) rust: String,
    pub(crate) node: String,
    pub(crate) lean: String,
    pub(crate) playwright: String,
    pub(crate) awiki: String,
    pub(crate) shear: String,
    pub(crate) deny: String,
    pub(crate) elan: String,
    pub(crate) tlc_sha: String,
}

fn between_quotes(source: &str, prefix: &str) -> Option<String> {
    let start = source.find(prefix)? + prefix.len();
    let rest = &source[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

fn pin_const(source: &str, name: &str) -> Option<String> {
    let prefix = format!("const {name}: &str = \"");
    source
        .split_once(&prefix)
        .and_then(|(_, rest)| rest.split_once('"').map(|(v, _)| v.to_owned()))
}

pub(crate) fn parse_pins(
    rust_toml: &str,
    lean_toolchain: Option<&str>,
    node_version: &str,
    package_json: Option<&str>,
    pins_rs: &str,
) -> Result<Pins, String> {
    let rust = rust_toml
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim() == "channel").then(|| value.trim().trim_matches('"').to_owned())
        })
        .ok_or("report tree rust-toolchain.toml has no channel pin")?;
    let lean = lean_toolchain
        .map(|toolchain| {
            toolchain
                .trim()
                .rsplit_once(':')
                .map_or(toolchain.trim(), |(_, v)| v)
                .trim_start_matches('v')
                .to_owned()
        })
        .unwrap_or_default();
    let node = node_version.trim().trim_start_matches('v').to_owned();
    let playwright = match package_json {
        Some(source) => {
            let package: serde_json::Value = serde_json::from_str(source)
                .map_err(|e| format!("report tree web/package.json: {e}"))?;
            package["devDependencies"]["@playwright/test"]
                .as_str()
                .or_else(|| package["dependencies"]["@playwright/test"].as_str())
                .map(|v| v.trim_start_matches(['^', '~', '=']).to_owned())
                .ok_or("report tree web/package.json has no @playwright/test pin")?
        }
        None => String::new(),
    };
    let awiki = pin_const(pins_rs, "AWIKI").ok_or("report tree pins.rs has no AWIKI pin")?;
    let shear = pin_const(pins_rs, "SHEAR").ok_or("report tree pins.rs has no SHEAR pin")?;
    let deny = pin_const(pins_rs, "DENY").ok_or("report tree pins.rs has no DENY pin")?;
    let elan = pin_const(pins_rs, "ELAN").ok_or("report tree pins.rs has no ELAN pin")?;
    let tlc_sha = pin_const(pins_rs, "TLC_SHA").ok_or("report tree pins.rs has no TLC_SHA pin")?;
    if rust.is_empty() || node.is_empty() {
        return Err("report tree has an empty verification pin".into());
    }
    Ok(Pins {
        rust,
        node,
        lean,
        playwright,
        awiki,
        shear,
        deny,
        elan,
        tlc_sha,
    })
}
