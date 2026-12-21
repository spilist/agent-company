#![allow(dead_code, unused_imports)]
use sha2::{Digest, Sha256};
use verify_pins::version_at_least;

#[path = "verify_environment_observe.rs"]
mod verify_observe;
#[path = "verify_environment_pins.rs"]
mod verify_pins;
pub(crate) use verify_observe::{Observed, browser_key, observe, playwright_inputs, shell_path};
pub(crate) use verify_pins::{Pins, parse_pins};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    Full,
    Macos,
    Docs,
}

impl Scope {
    pub(crate) fn token(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Macos => "macos",
            Self::Docs => "docs",
        }
    }
    pub(crate) fn parse(token: &str) -> Result<Self, String> {
        match token {
            "full" => Ok(Self::Full),
            "macos" => Ok(Self::Macos),
            "docs" => Ok(Self::Docs),
            other => Err(format!("unknown verification scope token {other:?}")),
        }
    }
    pub(crate) fn from_long(scope: &str) -> Option<Self> {
        if scope == "full verification" {
            Some(Self::Full)
        } else if scope.starts_with("macOS local verification:") {
            Some(Self::Macos)
        } else if scope.starts_with("documentation-only scope:") {
            Some(Self::Docs)
        } else {
            None
        }
    }
}

pub(crate) const KEYS: [&str; 19] = [
    "os",
    "arch",
    "rustc",
    "cargo",
    "node",
    "npm",
    "lake",
    "playwright",
    "awiki",
    "shear",
    "deny",
    "elan",
    "tlc",
    "nose",
    "env",
    "bwrap",
    "strace",
    "java",
    "chromium",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EnvironmentFields {
    pub(crate) os: String,
    pub(crate) arch: String,
    pub(crate) rustc: String,
    pub(crate) cargo: String,
    pub(crate) node: String,
    pub(crate) npm: String,
    pub(crate) lake: String,
    pub(crate) playwright: String,
    pub(crate) awiki: String,
    pub(crate) shear: String,
    pub(crate) deny: String,
    pub(crate) elan: String,
    pub(crate) tlc: String,
    pub(crate) nose: String,
    pub(crate) env: String,
    pub(crate) bwrap: String,
    pub(crate) strace: String,
    pub(crate) java: String,
    pub(crate) chromium: String,
}

pub(crate) fn clean(value: &str, limit: usize) -> String {
    let token: String = value
        .split_whitespace()
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-' | '~'))
        .take(limit)
        .collect();
    if token.is_empty() {
        "missing".into()
    } else {
        token
    }
}

pub(crate) fn token_from_output(name: &str, raw: &str, limit: usize) -> String {
    let line = raw
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim();
    let token = match name {
        "rustc" | "cargo" | "elan" | "bwrap" => line.split_whitespace().nth(1).unwrap_or(line),
        "node" => line.trim_start_matches('v'),
        "lake" => line
            .split_once("Lean version ")
            .and_then(|(_, rest)| rest.split(|c: char| c == ')' || c.is_whitespace()).next())
            .unwrap_or(line),
        "playwright" => line.strip_prefix("Version ").unwrap_or(line),
        "shear" => line.strip_prefix("Version:").unwrap_or(line),
        "deny" => line.strip_prefix("cargo-deny").unwrap_or(line),
        "strace" => line.split_once("version ").map_or(line, |(_, rest)| rest),
        "java" => line
            .split_once('"')
            .and_then(|(_, rest)| rest.split_once('"'))
            .map_or(line, |(v, _)| v),
        _ => line,
    };
    clean(token, limit)
}

impl EnvironmentFields {
    pub(crate) fn canonical(&self) -> String {
        let values = [
            &self.os,
            &self.arch,
            &self.rustc,
            &self.cargo,
            &self.node,
            &self.npm,
            &self.lake,
            &self.playwright,
            &self.awiki,
            &self.shear,
            &self.deny,
            &self.elan,
            &self.tlc,
            &self.nose,
            &self.env,
            &self.bwrap,
            &self.strace,
            &self.java,
            &self.chromium,
        ];
        KEYS.iter()
            .zip(values)
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(";")
    }

    fn scoped_values(&self, scope: Scope) -> Vec<(&'static str, &str)> {
        KEYS.iter()
            .copied()
            .zip([
                self.os.as_str(),
                self.arch.as_str(),
                self.rustc.as_str(),
                self.cargo.as_str(),
                self.node.as_str(),
                self.npm.as_str(),
                self.lake.as_str(),
                self.playwright.as_str(),
                self.awiki.as_str(),
                self.shear.as_str(),
                self.deny.as_str(),
                self.elan.as_str(),
                self.tlc.as_str(),
                self.nose.as_str(),
                self.env.as_str(),
                self.bwrap.as_str(),
                self.strace.as_str(),
                self.java.as_str(),
                self.chromium.as_str(),
            ])
            .filter(|(key, _)| match scope {
                Scope::Full => true,
                Scope::Macos => !matches!(*key, "bwrap" | "strace"),
                Scope::Docs => matches!(
                    *key,
                    "os" | "arch"
                        | "rustc"
                        | "cargo"
                        | "node"
                        | "awiki"
                        | "shear"
                        | "deny"
                        | "nose"
                        | "env"
                ),
            })
            .collect()
    }

    pub(crate) fn scoped_canonical(&self, scope: Scope) -> String {
        let fields = self
            .scoped_values(scope)
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(";");
        format!("{}\n{fields}", scope.token())
    }

    pub(crate) fn scope_digest(&self, scope: Scope) -> String {
        let digest = Sha256::digest(self.scoped_canonical(scope).as_bytes());
        digest.iter().map(|b| format!("{b:02x}")).collect()
    }

    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let parts: Vec<&str> = text.split(';').collect();
        if parts.len() != KEYS.len() {
            return Err("verification environment descriptor has the wrong field count".into());
        }
        let mut values = Vec::with_capacity(parts.len());
        for (part, key) in parts.iter().zip(KEYS.iter()) {
            let Some((found, value)) = part.split_once('=') else {
                return Err(format!(
                    "verification environment descriptor is malformed at {key}"
                ));
            };
            if found != *key || value.is_empty() {
                return Err(format!(
                    "verification environment descriptor expects {key}, found {found:?}"
                ));
            }
            if !value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-' | b'~'))
            {
                return Err(format!(
                    "verification environment descriptor field {key} is invalid"
                ));
            }
            let ok = match *key {
                "chromium" => {
                    value == "missing"
                        || (value.len() == 64
                            && value
                                .bytes()
                                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()))
                }
                "env" => {
                    value.len() == 16
                        && value
                            .bytes()
                            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                }
                "tlc" | "nose" => {
                    value == "missing"
                        || (value.len() == 16
                            && value
                                .bytes()
                                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()))
                }
                _ => value.len() <= 12,
            };
            if !ok {
                return Err(format!(
                    "verification environment descriptor field {key} is invalid"
                ));
            }
            values.push(value.to_owned());
        }
        let mut iter = values.into_iter();
        let mut next = || iter.next().expect("field count checked");
        let fields = Self {
            os: next(),
            arch: next(),
            rustc: next(),
            cargo: next(),
            node: next(),
            npm: next(),
            lake: next(),
            playwright: next(),
            awiki: next(),
            shear: next(),
            deny: next(),
            elan: next(),
            tlc: next(),
            nose: next(),
            env: next(),
            bwrap: next(),
            strace: next(),
            java: next(),
            chromium: next(),
        };
        if fields.canonical() != text {
            return Err("verification environment descriptor is not canonical".into());
        }
        Ok(fields)
    }

    fn relevant(&self, scope: Scope) -> Vec<(&'static str, &str)> {
        self.scoped_values(scope)
    }

    pub(crate) fn same_for(&self, other: &Self, scope: Scope) -> bool {
        self.relevant(scope) == other.relevant(scope)
    }

    fn require(&self, scope: Scope, values: &[(&str, &str)]) -> Result<(), String> {
        for (name, value) in values {
            if *value == "missing" {
                return Err(format!(
                    "verification receipt environment is missing {name} for the {} scope",
                    scope.token()
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn validate_pins(&self, scope: Scope, pins: &Pins) -> Result<(), String> {
        match scope {
            Scope::Full => {
                if self.os != "linux" {
                    return Err(format!(
                        "full verification receipt requires os=linux, found {}",
                        self.os
                    ));
                }
                self.require(
                    scope,
                    &[
                        ("arch", &self.arch),
                        ("env", &self.env),
                        ("rustc", &self.rustc),
                        ("cargo", &self.cargo),
                        ("node", &self.node),
                        ("npm", &self.npm),
                        ("lake", &self.lake),
                        ("playwright", &self.playwright),
                        ("awiki", &self.awiki),
                        ("shear", &self.shear),
                        ("deny", &self.deny),
                        ("elan", &self.elan),
                        ("tlc", &self.tlc),
                        ("nose", &self.nose),
                        ("bwrap", &self.bwrap),
                        ("strace", &self.strace),
                        ("java", &self.java),
                    ],
                )?;
                if self.chromium == "missing" || self.chromium.len() != 64 {
                    return Err("full verification receipt requires the chromium headless-shell content key".into());
                }
                self.pinned(scope, pins, true)
            }
            Scope::Macos => {
                if self.os != "macos" {
                    return Err(format!(
                        "macOS verification receipt requires os=macos, found {}",
                        self.os
                    ));
                }
                self.require(
                    scope,
                    &[
                        ("arch", &self.arch),
                        ("env", &self.env),
                        ("rustc", &self.rustc),
                        ("cargo", &self.cargo),
                        ("node", &self.node),
                        ("npm", &self.npm),
                        ("lake", &self.lake),
                        ("playwright", &self.playwright),
                        ("awiki", &self.awiki),
                        ("shear", &self.shear),
                        ("deny", &self.deny),
                        ("elan", &self.elan),
                        ("tlc", &self.tlc),
                        ("nose", &self.nose),
                        ("java", &self.java),
                    ],
                )?;
                if self.chromium == "missing" || self.chromium.len() != 64 {
                    return Err("macOS verification receipt requires the chromium headless-shell content key".into());
                }
                self.pinned(scope, pins, true)
            }
            Scope::Docs => {
                if self.os != "linux" && self.os != "macos" {
                    return Err(format!(
                        "documentation scope receipt has unsupported os={}",
                        self.os
                    ));
                }
                self.require(
                    scope,
                    &[
                        ("arch", &self.arch),
                        ("env", &self.env),
                        ("rustc", &self.rustc),
                        ("cargo", &self.cargo),
                        ("node", &self.node),
                        ("awiki", &self.awiki),
                        ("shear", &self.shear),
                        ("deny", &self.deny),
                        ("nose", &self.nose),
                    ],
                )?;
                self.pinned(scope, pins, false)
            }
        }
    }

    fn pinned(&self, scope: Scope, pins: &Pins, lean: bool) -> Result<(), String> {
        let expected = [
            ("rustc", self.rustc.as_str(), &pins.rust),
            ("cargo", self.cargo.as_str(), &pins.rust),
            ("awiki", self.awiki.as_str(), &pins.awiki),
            ("shear", self.shear.as_str(), &pins.shear),
            ("deny", self.deny.as_str(), &pins.deny),
        ];
        for (name, found, want) in expected {
            if found != want {
                return Err(format!(
                    "verification receipt {name} {found} does not match the report tree pin {want} for the {} scope",
                    scope.token()
                ));
            }
        }
        if !version_at_least(&self.node, &pins.node) {
            return Err(format!(
                "verification receipt node {} is older than the report tree pin {}",
                self.node, pins.node
            ));
        }
        if scope != Scope::Docs && self.playwright != pins.playwright {
            return Err(format!(
                "verification receipt playwright {} does not match the report tree pin {}",
                self.playwright, pins.playwright
            ));
        }
        if lean {
            if self.lake != pins.lean {
                return Err(format!(
                    "verification receipt lake {} does not match the report tree Lean pin {}",
                    self.lake, pins.lean
                ));
            }
            if self.elan != pins.elan {
                return Err(format!(
                    "verification receipt elan {} does not match the report tree pin {}",
                    self.elan, pins.elan
                ));
            }
            if self.tlc != pins.tlc_sha.get(..16).unwrap_or("") {
                return Err(format!(
                    "verification receipt tlc {} does not match the report tree TLC digest",
                    self.tlc
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "verify_environment_tests.rs"]
mod tests;
