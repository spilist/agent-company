//! `ac workspace show`: the whole snapshot, or without the top-level sections named by `--omit`,
//! which is how a reader reads on when the whole snapshot is over its bound.
use super::{Result, client};
use serde_json::Value;
use std::path::Path;

pub(super) fn run(endpoint: &str, credential: &str, tail: &[&str]) -> Result<Value> {
    let route = match tail {
        [] => "state".to_owned(),
        ["--omit", sections]
            if !sections.is_empty()
                && sections
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b == b'_' || b == b',') =>
        {
            format!("state?omit={sections}")
        }
        _ => return Err("Expected no argument or --omit SECTIONS, such as comments,wiki".into()),
    };
    client::call(endpoint, Path::new(credential), &route, None)
}
