//! One controller-owned board decision per host for an agy login that needs a person.
use super::super::{
    Result,
    delivery::overlord,
    push, threads,
    types::{Question, Withdrawal},
    worker::machines::{LoginState, LoginWatch, watch_login},
};
use crate::{journal, storage};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use std::time::Duration;

pub(crate) fn tick(
    root: &Path,
    overlord_base: Option<&str>,
    page: Option<&str>,
) -> Result<Option<Duration>> {
    let watches = watch_login(root);
    if watches.is_empty() {
        return Ok(None);
    }
    let roster = overlord_base.and_then(|base| overlord::roster(base).ok());
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    let at: String = tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| {
        row.get(0)
    })?;
    for watch in &watches {
        if watch.fresh {
            apply(&tx, root, watch, roster.as_ref(), page, &at)?;
        }
    }
    tx.commit()?;
    Ok(None)
}

fn apply(
    db: &Connection,
    root: &Path,
    watch: &LoginWatch,
    roster: Option<&overlord::Roster>,
    page: Option<&str>,
    at: &str,
) -> Result<()> {
    let prefix = format!(
        "login-agy-{}-",
        &storage::digest(watch.host.as_bytes())[..16]
    );
    let latest: Option<(String, String)> = db
        .query_row(
            "SELECT id,document FROM workspace_questions WHERE id LIKE ?1 ORDER BY sequence DESC LIMIT 1",
            [format!("{prefix}%")],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let latest = latest
        .map(|(id, document)| {
            let question: Question = serde_json::from_str(&document)?;
            Ok::<_, Box<dyn std::error::Error>>((id, question))
        })
        .transpose()?;
    match watch.state {
        LoginState::SignedIn => {
            if let Some((id, mut question)) = latest
                && question.withdrawal.is_none()
            {
                question.withdrawal = Some(Withdrawal {
                    actor: "controller".into(),
                    reason: "agy login confirmed by agy login --status".into(),
                    recorded_at: at.into(),
                });
                db.execute(
                    "UPDATE workspace_questions SET document=?2 WHERE id=?1",
                    params![id, serde_json::to_string(&question)?],
                )?;
            }
            Ok(())
        }
        LoginState::Required => {
            if let Some((id, question)) = &latest {
                let answered: bool = db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM workspace_answers WHERE question=?1)",
                    [id],
                    |row| row.get(0),
                )?;
                if question.withdrawal.is_none() && !answered {
                    return Ok(());
                }
            }
            let attempt = latest
                .as_ref()
                .and_then(|(id, _)| id.strip_prefix(&prefix))
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or(0)
                + 1;
            open(db, root, watch, &prefix, attempt, roster, page, at)
        }
        LoginState::Other => Ok(()),
    }
}

fn host_url(host: &str, roster: Option<&overlord::Roster>, page: Option<&str>) -> Option<String> {
    if let Some(roster) = roster {
        if host == roster.local {
            return page.map(str::to_owned);
        }
        if let Some(url) = roster.peers.get(host) {
            return Some(url.clone());
        }
    }
    page.map(str::to_owned)
}

fn text(host: &str, url: Option<&str>) -> (String, String) {
    let command = "AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1 agy login --no-browser";
    let body = format!("agy 로그인 필요: {host}\n이 기기에서 직접 로그인해 주세요: {command}");
    let link = url.map_or_else(
        || "Overlord 웹 Terminal 주소(AC_OVERLORD_PAGE)가 설정되지 않았습니다".into(),
        |url| format!("[Overlord 웹 Terminal]({url})"),
    );
    let grounds = format!(
        "1. {link}에서 **{host}**의 **+ New session**(pane이 없을 때) 또는 호스트 이름 영역을 탭/스와이프해 나오는 **New window**를 눌러 그 기기의 셸을 연다.\n2. 그 셸에서 위 명령을 실행해 표시된 링크를 열고, 받은 코드를 같은 터미널에 붙여넣는다.\n3. 로그인이 끝나면 ac의 다음 상태 확인(`agy login --status`)이 이 결정을 자동으로 닫는다."
    );
    (body, grounds)
}

#[allow(clippy::too_many_arguments)]
fn open(
    db: &Connection,
    root: &Path,
    watch: &LoginWatch,
    prefix: &str,
    attempt: u64,
    roster: Option<&overlord::Roster>,
    page: Option<&str>,
    at: &str,
) -> Result<()> {
    let question_id = format!("{prefix}{attempt}");
    let thread = format!("{question_id}-thread");
    let main = super::super::lifecycle::main_session(db)?;
    db.execute(
        "INSERT INTO workspace_threads(id,target_key,target,revision,generation,session,route_role) VALUES (?1,'main','{\"kind\":\"main\"}',1,1,?2,'main')",
        params![thread, main],
    )?;
    let basis = threads::basis(db, &thread)?;
    let url = host_url(&watch.host, roster, page);
    let (body, grounds) = text(&watch.host, url.as_deref());
    let question = Question {
        about: None,
        id: question_id.clone(),
        thread: thread.clone(),
        actor: "controller".into(),
        basis: basis.clone(),
        response_basis: basis,
        body: body.clone(),
        options: Vec::new(),
        respondent: "commander".into(),
        affects: Vec::new(),
        supersedes: None,
        recorded_at: at.into(),
        grounds,
        images: Vec::new(),
        evidence_html: String::new(),
        mending: false,
        mend_reason: None,
        withdrawal: None,
        recognition: None,
        tailscale: None,
        tailscale_approval_digest: None,
    };
    db.execute(
        "INSERT INTO workspace_questions(id,thread,supersedes,document) VALUES (?1,?2,NULL,?3)",
        params![question_id, thread, serde_json::to_string(&question)?],
    )?;
    push::outbox::announce_decision(db, root, &question_id, &thread, &body, at);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_text_names_the_host_command_and_non_loopback_web_terminal_steps() {
        let (body, grounds) = text("laptop", Some("https://overlord.test"));
        assert!(body.contains("laptop"));
        assert!(body.contains("AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1 agy login --no-browser"));
        assert!(grounds.contains("https://overlord.test"));
        assert!(grounds.contains("+ New session") && grounds.contains("New window"));
        assert!(grounds.contains("agy login --status"));
        let (_, fallback) = text("laptop", None);
        assert!(fallback.contains("AC_OVERLORD_PAGE"));
    }
}
