use super::{
    Pair, Result, Value, bound, fs, invalid, measure, unavailable, validate_unavailable_files,
};

pub(super) fn validate_saved(dir: &std::path::Path, pair: &Pair, saved: &Value) -> Result<Value> {
    if saved["outcome"] == "capture unavailable" {
        if !bound(saved, pair) {
            return Err(
                "Unavailable screen record no longer matches the tested integration".into(),
            );
        }
        if !unavailable(saved) {
            return Err("Incomplete or mixed unavailable screen record".into());
        }
        let retained = saved["retained"] == "before";
        if retained != dir.join("before").is_dir() {
            return Err(if retained {
                "Retained before photographs are missing"
            } else {
                "Retained before photographs have no matching obligation in screens.json"
            }
            .into());
        }
        validate_unavailable_files(dir, pair)?;
        return Ok(saved.clone());
    }
    let actual = measure(dir, pair, false)?;
    if &actual != saved {
        return Err(
            "Screen evidence no longer matches the tested integration and photographs".into(),
        );
    }
    Ok(actual)
}

pub(in crate::workspace::landing) fn validate_reserved(
    git: &std::path::Path,
    reserved: &Value,
) -> Result<()> {
    if reserved.is_null() {
        return Ok(());
    }
    let (Some(base), Some(head), Some(merge), Some(tree)) = (
        reserved["base"].as_str(),
        reserved["head"].as_str(),
        reserved["merge"].as_str(),
        reserved["tree"].as_str(),
    ) else {
        return Err("Reserved screen evidence has no tested integration".into());
    };
    let pair = Pair {
        base,
        head,
        merge,
        tree,
    };
    if let Some(reason) = invalid::read(git, &pair)? {
        return Err(reason.into());
    }
    let dir = git.join("ac-screens").join(merge);
    let saved: Value = serde_json::from_slice(&fs::read(dir.join("screens.json"))?)?;
    if &saved != reserved {
        return Err("Reserved screen evidence changed after merge confirmation".into());
    }
    validate_saved(&dir, &pair, reserved).map(|_| ())
}

/// The screen outcome as the installed comment words it.
pub(in crate::workspace::landing) fn summary(screens: &Value) -> String {
    let reason = screens["reason"]
        .as_str()
        .filter(|reason| !reason.trim().is_empty())
        .map(|reason| format!(" ({reason})"))
        .unwrap_or_default();
    format!("Screens {}{reason}", screens["outcome"])
}
