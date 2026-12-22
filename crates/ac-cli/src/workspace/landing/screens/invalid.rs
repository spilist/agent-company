use super::{Pair, Result, Value, fs, json};

fn marker(git: &std::path::Path, pair: &Pair) -> std::path::PathBuf {
    git.join("ac-screens")
        .join(format!("{}.invalid.json", pair.merge))
}

pub(super) fn read(git: &std::path::Path, pair: &Pair) -> Result<Option<String>> {
    let path = marker(git, pair);
    if !path.try_exists()? {
        return Ok(None);
    }
    let record: Value = serde_json::from_slice(&fs::read(path)?)?;
    if record["base"] != pair.base
        || record["head"] != pair.head
        || record["merge"] != pair.merge
        || record["tree"] != pair.tree
    {
        return Err("Recorded product screen observation has a different integration".into());
    }
    let reason = record["reason"]
        .as_str()
        .ok_or("Recorded product screen observation has no reason")?;
    if reason.trim().is_empty() {
        return Err("Recorded product screen observation has no reason".into());
    }
    Ok(Some(reason.to_owned()))
}

pub(super) fn write(git: &std::path::Path, pair: &Pair, reason: &str) -> Result<()> {
    fs::create_dir_all(git.join("ac-screens"))?;
    let path = marker(git, pair);
    let temp = tempfile::Builder::new()
        .prefix(&format!("{}.invalid.", pair.merge))
        .tempdir_in(git.join("ac-screens"))?;
    fs::write(
        temp.path().join("record"),
        serde_json::to_vec_pretty(&json!({
            "base":pair.base,"head":pair.head,"merge":pair.merge,"tree":pair.tree,
            "outcome":"product observation","reason":reason,
        }))?,
    )?;
    fs::rename(temp.path().join("record"), path)?;
    Ok(())
}

pub(super) fn clear(git: &std::path::Path, pair: &Pair) -> Result<()> {
    let path = marker(git, pair);
    if path.try_exists()? {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_product_observation_is_bound_to_exactly_one_integration() {
        let root = tempfile::tempdir().unwrap();
        let pair = Pair {
            base: "1111111111111111111111111111111111111111",
            head: "2222222222222222222222222222222222222222",
            merge: "3333333333333333333333333333333333333333",
            tree: "4444444444444444444444444444444444444444",
        };
        write(root.path(), &pair, "expected region missing").unwrap();
        assert_eq!(
            read(root.path(), &pair).unwrap().as_deref(),
            Some("expected region missing")
        );
        let other = Pair {
            base: pair.base,
            head: pair.head,
            merge: pair.merge,
            tree: "5555555555555555555555555555555555555555",
        };
        assert!(read(root.path(), &other).is_err());
        clear(root.path(), &pair).unwrap();
        assert_eq!(read(root.path(), &pair).unwrap(), None);
    }

    #[test]
    fn a_product_observation_outranks_an_existing_unavailable_record() {
        let root = tempfile::tempdir().unwrap();
        let pair = Pair {
            base: "1111111111111111111111111111111111111111",
            head: "2222222222222222222222222222222222222222",
            merge: "3333333333333333333333333333333333333333",
            tree: "4444444444444444444444444444444444444444",
        };
        super::super::write_unavailable_locked(root.path(), &pair, "browser unavailable").unwrap();
        write(root.path(), &pair, "expected region missing").unwrap();
        let error = super::super::read_record(root.path(), &pair, false)
            .unwrap_err()
            .to_string();
        assert!(error.contains("expected region missing"), "{error}");
    }
}
