use super::{Path, Result, ask, base, fs, held, json, key_path, overlord, slots, window};

pub(super) fn finish(store: &Path, command: &[&str], name: &str, token: &str) -> Result<()> {
    let vacancy = || -> Result<()> {
        if !token.is_empty() {
            let (actual, tree, files, record) = held(name)?;
            if actual != token {
                return Err("The local claim changed".into());
            }
            let (_, _, child) = window::markers(token, &files)?;
            let slot = tree.parent().ok_or("Missing slot root")?;
            if overlord::sessions(&base()?)?.iter().any(|pane| {
                let path = Path::new(&pane.cwd);
                let same = json!(pane.pane) == record["pane"]
                    && ((json!(pane.pid) == record["pid"]
                        && json!(pane.started) == record["started"])
                        || child.as_ref() == Some(&pane.pid.to_string()));
                same || (json!(pane.pane) == record["pane"] && !path.is_absolute())
                    || path.starts_with(slot)
                    || path.canonicalize().is_ok_and(|p| p.starts_with(slot))
            }) {
                return Err("An observed pane may still occupy this slot".into());
            }
        }
        Ok(())
    };
    vacancy()?;
    let reply = ask(command, &json!({"op":"finish","name":name,"gone":true}))?;
    if reply["act"] != "finished" {
        return Err(format!("The controller did not finish {name}: {reply}").into());
    }
    let key = key_path(store, name)?;
    if key.exists() {
        fs::remove_file(key)?;
    }
    if !token.is_empty() {
        vacancy()?;
        slots::release(token, false)?;
    }
    Ok(())
}
