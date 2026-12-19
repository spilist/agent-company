use super::*;

pub fn unsent_subject(name: &str) -> String {
    format!("Worker {name} unsent text not preserved")
}

#[allow(clippy::too_many_arguments)]
pub fn show_unsent_lost(
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    view: &Value,
    pane: &str,
    token: &str,
) -> Result<()> {
    let summary = format!(
        "Worker {name} closed pane {pane}: unsent text in this worker window is not preserved (이 대원 창의 미전송 글은 보존되지 않음)"
    );
    show(
        endpoint,
        starter,
        name,
        acting,
        view,
        unsent_subject(name),
        "unsent-text",
        summary,
        token,
        86400,
    )
}

pub(crate) fn warn_unsent_lost(
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    record: &Value,
    token: &str,
) -> Result<()> {
    let now = client::json_call(endpoint, starter, "state", None)?;
    show_unsent_lost(
        endpoint,
        starter,
        name,
        acting,
        &now,
        record["pane"].as_str().unwrap_or_default(),
        token,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn reconcile_closed(
    endpoint: &str,
    starter: &Path,
    name: &str,
    acting: Option<&str>,
    files: &Path,
    record: &Value,
    token: &str,
    marked: bool,
) -> Result<()> {
    warn_unsent_lost(endpoint, starter, name, acting, record, token)?;
    if !marked {
        super::super::window::write(token, files.join("exit"), "")?;
    }
    Ok(())
}
