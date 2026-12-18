//! Helpers for one reviewer run: arguments, temp prompt, read-only checks and selection.
use super::super::{launch, rotation};
use super::Result;
use super::check::{Args, skill_snapshot, tree_state};
use super::record::RunRecord;
use crate::{storage::digest, workspace::settings::worker_setting};
use ac_agents::worker::ReviewerKind;
use serde_json::Value;
use std::{fs, path::Path, process::Command};

pub(super) fn prepare_temp(
    effective: &str,
) -> Result<(tempfile::TempDir, std::path::PathBuf, String)> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("prompt.md");
    fs::write(&path, effective)?;
    let sha = digest(effective.as_bytes());
    Ok((temp, path, sha))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn add_argv(
    command: &mut Command,
    agent: &str,
    binding: &ac_agents::account::Binding,
    profile: &Option<String>,
    model: &Option<String>,
    temp: &Path,
    last_message: &Path,
    instruction: &str,
) -> Result<()> {
    let kind = ac_agents::worker::worker(agent)
        .and_then(|worker| worker.reviewer_kind())
        .ok_or_else(|| format!("지원하지 않는 검토자 CLI: {agent}"))?;
    match kind {
        ReviewerKind::JsonLines => {
            command
                .args([
                    "exec",
                    "--json",
                    "--sandbox",
                    "read-only",
                    "--skip-git-repo-check",
                    "--color",
                    "never",
                    "--output-last-message",
                ])
                .arg(last_message);
            if let Some(profile) = profile {
                command.args(["--profile", profile]);
            }
            if let Some(model) = model {
                command.args(["--model", model]);
            }
            command.arg(instruction);
        }
        ReviewerKind::SingleJson => {
            command
                .args([
                    "-p",
                    "--output-format",
                    "json",
                    "--permission-mode",
                    "default",
                    "--tools",
                    "Read,Grep,Glob",
                    "--disallowedTools",
                    "Edit,Write,NotebookEdit",
                    "--strict-mcp-config",
                    "--mcp-config",
                    "{\"mcpServers\":{}}",
                    "--setting-sources",
                    "",
                    "--settings",
                    "{\"disableAllHooks\":true}",
                    "--no-session-persistence",
                    "--add-dir",
                ])
                .arg(temp);
            if let Some(model) = model {
                command.args(["--model", model]);
            }
            command.arg(instruction);
        }
        ReviewerKind::StreamJson => {
            command.args(["run", "--auto", "--format", "json", "--agent", "plan"]);
            if binding.opencode_db() {
                command.arg("--standalone");
            }
            if let Some(model) = model {
                command.args(["--model", model]);
            }
            command.arg("--title").arg("reviewer run");
            command.arg(instruction);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn check_unchanged(
    tree: &Path,
    head: &str,
    status_hash: &str,
    effective: &Path,
    effective_sha: &str,
    prompt_path: &Path,
    prompt_sha: &str,
    skill_sha: &str,
) -> std::result::Result<(), String> {
    let effective_after = fs::read(effective)
        .map(|bytes| digest(&bytes))
        .unwrap_or_default();
    let prompt_after = fs::read(prompt_path)
        .map(|bytes| digest(&bytes))
        .unwrap_or_default();
    let skill_after = skill_snapshot(tree).map(|(_, sha)| sha).unwrap_or_default();
    let tree_after = tree_state(tree);
    if effective_after != effective_sha
        || prompt_after != prompt_sha
        || skill_after != skill_sha
        || !matches!(tree_after, Ok((after, status)) if after == head && status == status_hash)
    {
        return Err("실행 중 작업 트리/프롬프트/스킬 사본이 변경됨".into());
    }
    Ok(())
}

type Selection = (
    String,
    ac_agents::account::Binding,
    Option<String>,
    Option<launch::Pair>,
    bool,
    Option<String>,
    Option<String>,
    String,
);

pub(super) fn select(
    args: &Args,
    _record: &RunRecord,
    _proposal_info: Option<&Value>,
) -> Result<Selection> {
    let (agent, binding, model, pair, fallback) = if let Some(spec) = &args.agent {
        let (name, explicit) = spec
            .split_once(':')
            .map_or((spec.as_str(), None), |(a, m)| (a, Some(m)));
        let worker = ac_agents::worker::worker(name).ok_or("AGENT가 알려진 CLI가 아님")?;
        if !worker.reviewer() {
            return Err(format!("{name} CLI에는 비대화형 검토 레시피가 없음").into());
        }
        let binding = rotation::named_binding_with(name, &worker_setting)?;
        let model = launch::model_with(worker, explicit, &worker_setting)?;
        (name.to_owned(), binding, model, None, false)
    } else {
        let base =
            worker_setting("AC_OVERLORD")?.ok_or("자동 검토자 선택에는 AC_OVERLORD가 필요함")?;
        let selected = rotation::select_reviewer(&args.store, &base)?;
        (
            selected.agent,
            selected.binding,
            selected.model,
            selected.pair,
            selected.fallback,
        )
    };
    let profile = binding.route().map(|route| route.profile.clone());
    let provider = binding.route().map(|route| route.provider.clone());
    let account = binding.account().to_owned();
    let model = model.or_else(|| binding.configured_model());
    Ok((
        agent, binding, model, pair, fallback, profile, provider, account,
    ))
}
