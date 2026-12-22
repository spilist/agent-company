use super::{Claim, Kind, Processes, RECORD, Result, load, millis, observe};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::workspace::worker) struct Member {
    pub slot: u64,
    pub agent: Option<String>,
    pub name: Option<String>,
    pub task: Option<String>,
    pub sortie: Option<String>,
    pub kinds: Vec<Kind>,
    pub sampled_at: u64,
    pub advanced_at: u64,
    pub readable: bool,
    pub candidate: bool,
}

pub(in crate::workspace::worker) fn cron_file(tree: &Path, name: &str) -> Option<PathBuf> {
    Some(tree.parent()?.join(name))
}

pub(in crate::workspace::worker) const CRON_RECORD: &str = "cron-progress.json";
pub(in crate::workspace::worker) const CRON_MEMBER: &str = "cron-member.json";

fn pid(text: &str) -> Option<i32> {
    text.trim().parse().ok().filter(|p: &i32| *p > 1)
}

fn written(path: &Path) -> Option<u64> {
    millis(fs::metadata(path).ok()?.modified().ok()?)
}

pub(in crate::workspace::worker) fn turn(
    pane: &crate::workspace::delivery::overlord::Pane,
    now: u64,
) -> Option<u64> {
    let _ = now;
    [&pane.task["started_at"], &pane.task["finished_at"]]
        .into_iter()
        .filter_map(serde_json::Value::as_u64)
        .max()
}

pub(in crate::workspace::worker) fn pane_claim<'a>(
    token: &'a str,
    tree: &'a Path,
    files: &Path,
    record: &serde_json::Value,
    pane: Option<&crate::workspace::delivery::overlord::Pane>,
    sortie: Option<String>,
    now: u64,
) -> Claim<'a> {
    let agent = fs::read_to_string(files.join("agent"))
        .ok()
        .and_then(|t| pid(&t));
    Claim {
        token,
        tree,
        record: files.join(RECORD),
        launcher: record["pid"].as_i64().and_then(|p| i32::try_from(p).ok()),
        excluded: agent.into_iter().collect(),
        log: None,
        turn: pane.and_then(|p| turn(p, now)),
        started: written(&files.join("worker.json")),
        sortie,
    }
}

fn describe<'a>(
    owner: &str,
    token: &'a str,
    tree: &'a Path,
    panes: &[crate::workspace::delivery::overlord::Pane],
    now: u64,
) -> Option<(Claim<'a>, Member)> {
    let member = |agent: Option<String>, name: Option<String>| Member {
        slot: crate::slots::parse_token(token).map_or(0, |(slot, _)| slot as u64),
        agent,
        name,
        task: None,
        sortie: None,
        kinds: Vec::new(),
        sampled_at: 0,
        advanced_at: 0,
        readable: false,
        candidate: false,
    };
    if owner.starts_with("cron2-") {
        let marker: serde_json::Value =
            serde_json::from_slice(&fs::read(cron_file(tree, "cron-wake.json")?).ok()?).ok()?;
        let launcher = fs::read_to_string(cron_file(tree, "cron-wake.group")?)
            .ok()
            .and_then(|t| pid(&t));
        let bound: Option<serde_json::Value> = fs::read(cron_file(tree, CRON_MEMBER)?)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        let mut row = member(owner.rsplit(':').next().map(str::to_owned), None);
        if let Some(bound) = bound.filter(|b| b["claim"] == token) {
            row.task = bound["task"].as_str().map(str::to_owned);
            row.sortie = bound["sortie"].as_str().map(str::to_owned);
        }
        let claim = Claim {
            token,
            tree,
            record: cron_file(tree, CRON_RECORD)?,
            launcher,
            excluded: Vec::new(),
            log: marker["log"].as_str().map(PathBuf::from),
            turn: None,
            started: written(&cron_file(tree, "cron-wake.json")?),
            sortie: row.sortie.clone(),
        };
        return Some((claim, row));
    }
    let files = crate::workspace::worker::window::control(tree).ok()?;
    let record: serde_json::Value =
        serde_json::from_slice(&fs::read(files.join("worker.json")).ok()?).ok()?;
    let mut row = member(
        record["agent"].as_str().map(str::to_owned),
        Some(owner.to_owned()),
    );
    row.task = record["task"].as_str().map(str::to_owned);
    let agent = fs::read_to_string(files.join("agent"))
        .ok()
        .and_then(|t| pid(&t));
    let pane = panes.iter().find(|p| {
        let shell = serde_json::json!(p.pid) == record["pid"]
            && serde_json::json!(p.started) == record["started"];
        let child = agent.is_some_and(|a| i64::from(a) == p.pid as i64);
        serde_json::json!(p.pane) == record["pane"]
            && (shell || child)
            && p.agent != "shell"
            && !p.state_approx
    });
    let claim = pane_claim(token, tree, &files, &record, pane, None, now);
    Some((claim, row))
}

pub(in crate::workspace::worker) fn members(base: &str, now: u64) -> Option<Vec<Member>> {
    let list = crate::slots::list().ok()?;
    let processes = Processes::read();
    let listed = crate::workspace::delivery::overlord::sessions(base).ok();
    let panes = listed.as_deref().unwrap_or_default();
    let mut found = Vec::new();
    for slot in list["slots"].as_array().into_iter().flatten() {
        let (Some(owner), Some(tree), Some(token)) = (
            slot["owner"].as_str(),
            slot["tree"].as_str(),
            slot["token"].as_str(),
        ) else {
            continue;
        };
        let unknown = Member {
            slot: crate::slots::parse_token(token).map_or(0, |(slot, _)| slot as u64),
            agent: None,
            name: (!owner.starts_with("cron2-")).then(|| owner.to_owned()),
            task: None,
            sortie: None,
            kinds: Vec::new(),
            sampled_at: 0,
            advanced_at: 0,
            readable: false,
            candidate: false,
        };
        let Some((claim, mut row)) = describe(owner, token, Path::new(tree), panes, now) else {
            found.push(unknown);
            continue;
        };
        if listed.is_none() && !owner.starts_with("cron2-") {
            if let Some(last) = load(&claim.record, claim.token) {
                row.kinds = last.kinds;
                row.sampled_at = last.sampled_at;
                row.advanced_at = last.advanced_at;
            }
            found.push(row);
            continue;
        }
        let Ok(state) = observe(&claim, Some(&processes), now) else {
            found.push(Member {
                task: row.task,
                agent: row.agent,
                ..unknown
            });
            continue;
        };
        row.kinds = state.kinds.clone();
        row.sampled_at = state.sampled_at;
        row.advanced_at = state.advanced_at;
        row.readable = state.readable;
        row.candidate = state.candidate;
        if row.sortie.is_none() {
            row.sortie = state.sortie;
        }
        found.push(row);
    }
    Some(found)
}

pub(crate) fn apply(
    endpoint: &str,
    credential: &str,
    acting: Option<&Path>,
    request: &serde_json::Value,
) -> Result<serde_json::Value> {
    let receipt = crate::workspace::client::acting_call(
        endpoint,
        Path::new(credential),
        acting,
        "commands",
        Some(request),
    )?;
    bind_turn(request, &receipt);
    Ok(receipt)
}

fn bind_turn(request: &serde_json::Value, receipt: &serde_json::Value) {
    let Some(path) = std::env::var_os("AC_CRON_MEMBER").map(PathBuf::from) else {
        return;
    };
    let command = &request["command"];
    let sortie = match command["operation"].as_str() {
        Some("take") => receipt["result"]["key"].as_str(),
        Some("report" | "wait") => command["sortie"].as_str(),
        _ => None,
    };
    let (Some(task), Some(sortie)) = (command["task"].as_str(), sortie) else {
        return;
    };
    let _ = write_binding(&path, task, sortie);
}

pub(in crate::workspace::worker) fn write_binding(
    path: &Path,
    task: &str,
    sortie: &str,
) -> Result<()> {
    if path.file_name().and_then(|n| n.to_str()) != Some(CRON_MEMBER) {
        return Err("Not a cron turn binding".into());
    }
    let marker = path.with_file_name("cron-wake.json");
    let marker: serde_json::Value = serde_json::from_slice(&fs::read(marker)?)?;
    let claim = marker["token"].as_str().ok_or("Cron marker has no claim")?;
    save_json(
        path,
        &serde_json::json!({"claim":claim,"task":task,"sortie":sortie}),
    )
}

fn save_json(path: &Path, value: &serde_json::Value) -> Result<()> {
    let staged = path.with_extension("json.new");
    fs::write(&staged, serde_json::to_vec(value)?)?;
    fs::rename(staged, path)?;
    Ok(())
}

#[cfg(test)]
#[path = "members_tests.rs"]
mod tests;
