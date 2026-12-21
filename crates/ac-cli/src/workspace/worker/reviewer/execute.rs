use super::super::{overlord, rotation};
use super::check::{
    Args, PROMPT_CAP, effective_prompt, now_ms, parse_args, read_bounded, skill_snapshot,
    tree_state, verify_subject,
};
use super::prepare::{add_argv, check_unchanged, prepare_temp, select};
use super::record::{RunRecord, record_json};
use super::seen::{Reader, Seen};
use super::{
    Result, context, emit, existing_id, fail, ledger, output, post_comment, publish_failed, record,
};
use crate::{storage::digest, workspace::settings::worker_setting};
use std::{fs, time::Instant};

pub(crate) fn run(raw: &[String]) -> Result<()> {
    let args = parse_args(raw)?;
    let id = args.id.clone().unwrap_or_else(|| {
        let mut bytes = [0u8; 16];
        let _ = getrandom::fill(&mut bytes);
        format!(
            "reviewer-{}",
            bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
        )
    });
    let args = Args {
        id: Some(id.clone()),
        ..args
    };
    let at = now_ms();
    let deadline = at
        .saturating_add(args.seconds.saturating_mul(1000))
        .saturating_add(60_000);
    let mut record = RunRecord {
        id: id.clone(),
        thread: args.thread.clone(),
        at,
        status: "started".into(),
        path: Some(args.tree.to_string_lossy().into_owned()),
        ..RunRecord::default()
    };
    if let Some((stored, destination)) =
        ledger::insert_started(&args.store, &record, deadline, &args.endpoint)?
    {
        if destination == ledger::Destination::Different
            || (destination == ledger::Destination::Legacy && stored.record.status != "succeeded")
        {
            return super::unconfirmed_destination(&stored.record);
        }
        let prompt_bytes = read_bounded(&args.prompt, PROMPT_CAP, "프롬프트 파일")?;
        let prompt_sha = digest(&prompt_bytes);
        let tree = fs::canonicalize(&args.tree)?;
        let (head, _) = tree_state(&tree)?;
        let (_, skill_sha) = skill_snapshot(&tree)?;
        let info = match verify_subject(&args, &tree, &head) {
            Ok((_, info, _)) => info,
            Err(_)
                if destination == ledger::Destination::Legacy
                    && args.subject.starts_with("proposal:")
                    && stored.record.subject.as_deref() == Some(&args.subject) =>
            {
                return super::unconfirmed_destination(&stored.record);
            }
            Err(error) => return Err(error),
        };
        return existing_id(
            &args,
            stored,
            (&prompt_sha, &skill_sha, &head),
            info.as_ref(),
            deadline,
            destination,
        );
    }
    ledger::reconcile_stale(&args.store, at)?;
    ledger::prune(&args.store, at)?;
    let tree = match fs::canonicalize(&args.tree) {
        Ok(tree) if tree.is_dir() => tree,
        Ok(_) => {
            return fail(
                &args,
                record,
                deadline,
                "--tree must be a directory".into(),
                "",
                None,
            );
        }
        Err(error) => {
            return fail(
                &args,
                record,
                deadline,
                format!("--tree를 읽을 수 없음: {error}"),
                "",
                None,
            );
        }
    };
    let prompt_bytes = match read_bounded(&args.prompt, PROMPT_CAP, "프롬프트 파일") {
        Ok(bytes) => bytes,
        Err(error) => return fail(&args, record, deadline, error.to_string(), "", None),
    };
    let prompt_text = match String::from_utf8(prompt_bytes.clone()) {
        Ok(text) if !text.trim().is_empty() => text,
        _ => {
            return fail(
                &args,
                record,
                deadline,
                "프롬프트 파일이 비어 있거나 UTF-8이 아님".into(),
                "",
                None,
            );
        }
    };
    let prompt_sha = digest(&prompt_bytes);
    let prompt_path = match fs::canonicalize(&args.prompt) {
        Ok(path) => path,
        Err(error) => {
            return fail(
                &args,
                record,
                deadline,
                format!("프롬프트 경로를 확인할 수 없음: {error}"),
                "",
                None,
            );
        }
    };
    let (head, status_hash) = match tree_state(&tree) {
        Ok(state) => state,
        Err(error) => return fail(&args, record, deadline, error.to_string(), "", None),
    };
    let (skill_files, skill_sha) = match skill_snapshot(&tree) {
        Ok(skill) => skill,
        Err(error) => return fail(&args, record, deadline, error.to_string(), "", None),
    };
    let (subject, proposal_info, proposal_content) = match verify_subject(&args, &tree, &head) {
        Ok(value) => value,
        Err(error) => return fail(&args, record, deadline, error.to_string(), "", None),
    };
    record.subject = Some(subject);
    record.prompt_sha256 = Some(prompt_sha.clone());
    record.critique_skill_sha256 = Some(skill_sha.clone());
    record.path = Some(tree.to_string_lossy().into_owned());
    record.commit = Some(head.clone());
    ledger::save(&args.store, &record, None, 0, 0, deadline)?;
    let effective = match effective_prompt(&skill_files, &prompt_text, proposal_content.as_deref())
    {
        Ok(text) => text,
        Err(error) => {
            return fail(
                &args,
                record,
                deadline,
                error.to_string(),
                "",
                proposal_info.as_ref(),
            );
        }
    };
    let selected = match select(&args, &record, proposal_info.as_ref()) {
        Ok(value) => value,
        Err(error) => {
            return fail(
                &args,
                record,
                deadline,
                error.to_string(),
                "",
                proposal_info.as_ref(),
            );
        }
    };
    let (agent, binding, model, pair, fallback, profile, provider, account) = selected;
    record.agent = Some(agent.clone());
    record.profile = profile.clone();
    record.provider = provider.clone();
    record.account = Some(account.clone());
    record.model = model.clone();
    ledger::save(&args.store, &record, None, 0, 0, deadline)?;
    if let Err(error) = binding.verify(rotation::PROVIDER_KEYS) {
        return fail(
            &args,
            record,
            deadline,
            format!("검토자 로그인/키 재확인 실패: {error}"),
            "",
            proposal_info.as_ref(),
        );
    }
    let provider_key = match binding.verified_provider_key(rotation::PROVIDER_KEYS) {
        Ok(key) => key,
        Err(error) => {
            return fail(
                &args,
                record,
                deadline,
                format!("검토자 로그인/키 재확인 실패: {error}"),
                "",
                proposal_info.as_ref(),
            );
        }
    };
    let (temp, effective_file, effective_sha) = match prepare_temp(&effective) {
        Ok(value) => value,
        Err(error) => {
            return fail(
                &args,
                record,
                deadline,
                error.to_string(),
                "",
                proposal_info.as_ref(),
            );
        }
    };
    let instruction = format!(
        "Read the file {} and do what it says.",
        effective_file.display()
    );
    let last_message = temp.path().join("last-message.txt");
    let mut command = match binding.command(&agent) {
        Ok(command) => command,
        Err(error) => {
            return fail(
                &args,
                record,
                deadline,
                error.to_string(),
                "",
                proposal_info.as_ref(),
            );
        }
    };
    command.current_dir(&tree);
    if let Ok(lang) = std::env::var("LANG") {
        command.env("LANG", lang);
    }
    if let Some((variable, value)) = provider_key {
        command.env(variable, value);
    }
    if let Some(pair) = &pair {
        let snapshot = worker_setting("AC_OVERLORD")
            .ok()
            .flatten()
            .and_then(|base| overlord::quotas(&base).ok());
        let config = pair.entry_config(&binding, fallback, snapshot.as_ref());
        command.env("OPENCODE_CONFIG_CONTENT", config.to_string());
    }
    if let Err(error) = add_argv(
        &mut command,
        &agent,
        &binding,
        &profile,
        &model,
        temp.path(),
        &last_message,
        &instruction,
    ) {
        return fail(
            &args,
            record,
            deadline,
            error.to_string(),
            "",
            proposal_info.as_ref(),
        );
    }
    let started = Instant::now();
    let exec = output::run(command, args.seconds);
    record.duration_ms = Some(started.elapsed().as_millis() as u64);
    record.exit = exec.exit;
    let stderr = output::stderr_tail(&exec.stderr);
    let changed = check_unchanged(
        &tree,
        &head,
        &status_hash,
        &effective_file,
        &effective_sha,
        &prompt_path,
        &prompt_sha,
        &skill_sha,
    );
    if let Some(error) = exec.spawn_error {
        return fail(
            &args,
            record,
            deadline,
            error,
            &stderr,
            proposal_info.as_ref(),
        );
    }
    if let Err(reason) = changed {
        return fail(
            &args,
            record,
            deadline,
            reason,
            &stderr,
            proposal_info.as_ref(),
        );
    }
    if exec.timed_out {
        return fail(
            &args,
            record,
            deadline,
            format!("검토자 실행이 {}초 시간 제한을 넘어 종료됨", args.seconds),
            &stderr,
            proposal_info.as_ref(),
        );
    }
    if exec.over_limit {
        return fail(
            &args,
            record,
            deadline,
            "검토자 CLI 출력이 한도를 넘음".into(),
            &stderr,
            proposal_info.as_ref(),
        );
    }
    if exec.exit != Some(0) {
        let reason = match exec.exit {
            Some(code) => format!("검토자 CLI가 종료 코드 {code}로 실패"),
            None => "검토자 CLI가 신호로 종료됨".into(),
        };
        return fail(
            &args,
            record,
            deadline,
            reason,
            &stderr,
            proposal_info.as_ref(),
        );
    }
    if exec.drain_incomplete {
        return fail(
            &args,
            record,
            deadline,
            "검토자 CLI 종료 뒤 프로세스 그룹 밖의 프로세스가 출력 파이프를 쥐고 있어 출력을 끝까지 읽지 못함".into(),
            &stderr,
            proposal_info.as_ref(),
        );
    }
    let parsed = match output::parse(&agent, &exec.stdout, Some(&last_message), model.as_deref()) {
        Ok(parsed) => parsed,
        Err(reason) => {
            return fail(
                &args,
                record,
                deadline,
                reason,
                &stderr,
                proposal_info.as_ref(),
            );
        }
    };
    record.session = Some(parsed.session);
    record.model = Some(parsed.model);
    record.tokens = parsed.tokens;
    let result = parsed.result;
    let mut prepared = record.clone();
    prepared.status = "succeeded".into();
    prepared.comment = Some(id.clone());
    prepared.reason = None;
    let (mut ready, bodies) = match record::render_success(&prepared, &result) {
        Ok(value) => value,
        Err(reason) => {
            return fail(
                &args,
                record,
                deadline,
                reason,
                &stderr,
                proposal_info.as_ref(),
            );
        }
    };
    let parts = bodies.len() as u64;
    let mut posting = ready.clone();
    posting.status = "posting".into();
    posting.comment = None;
    ledger::save(&args.store, &posting, Some(&result), parts, 0, deadline)?;
    let (mut posted, mut first) = (0u64, None);
    for (index, body) in bodies.iter().enumerate() {
        let part = index as u64 + 1;
        let key = if part == 1 {
            id.clone()
        } else {
            format!("{id}-p{part}")
        };
        if let Err(error) = post_comment(&args.endpoint, &args.key, &args.thread, &key, body) {
            return publish_failed(
                &args,
                ready.clone(),
                &result,
                parts,
                posted,
                deadline,
                proposal_info.as_ref(),
                format!("댓글 조각 {part}/{parts} 게시 실패: {error} (posted {posted})"),
            );
        }
        posted = part;
        if first.is_none() {
            first = Some(key);
        }
        let mut intermediate = ready.clone();
        intermediate.status = "posting".into();
        intermediate.comment = first.clone();
        ledger::save(
            &args.store,
            &intermediate,
            Some(&result),
            parts,
            posted,
            deadline,
        )?;
    }
    let reader = Reader::open(&args);
    for (index, body) in bodies.iter().enumerate() {
        let part = index as u64 + 1;
        let key = if part == 1 {
            id.clone()
        } else {
            format!("{id}-p{part}")
        };
        match reader.seen(&key) {
            Seen::Body(seen) if seen == *body => {}
            Seen::Body(_) | Seen::Absent => {
                return publish_failed(
                    &args,
                    ready.clone(),
                    &result,
                    parts,
                    posted,
                    deadline,
                    proposal_info.as_ref(),
                    format!("댓글 조각 {part}/{parts} 게시 후 기록을 찾을 수 없음"),
                );
            }
            Seen::Unreadable => {
                return release_after_publication(
                    &args,
                    &posting,
                    &result,
                    parts,
                    posted,
                    deadline,
                    format!(
                        "댓글 조각 {part}/{parts} 게시 후 {}에서 읽지 못해 확인하지 못함",
                        args.endpoint
                    ),
                );
            }
        }
    }
    ready.comment = first;
    ready.verified = true;
    ledger::save(&args.store, &ready, Some(&result), parts, posted, deadline)?;
    emit(
        record_json(&ready, Some(&result), context(&ready)),
        proposal_info.as_ref(),
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn release_after_publication(
    args: &Args,
    record: &RunRecord,
    result: &str,
    parts: u64,
    posted: u64,
    deadline: u64,
    reason: String,
) -> Result<()> {
    let mut notice = record.clone();
    notice.status = "failed".into();
    notice.reason = Some(reason.clone());
    let key = format!("{}-fail-{posted}-{}", notice.id, now_ms());
    let body = record::failure_body(&notice, "");
    let reason = match post_comment(&args.endpoint, &args.key, &args.thread, &key, &body) {
        Ok(()) => reason,
        Err(error) => format!("{reason}; 실패 댓글 기록 실패: {error}"),
    };
    super::release_unconfirmed(args, record, result, parts, posted, deadline, reason)
}
