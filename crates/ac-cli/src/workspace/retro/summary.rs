use super::{Connection, Result};
use serde_json::{Value, json};

/// Display text and the original record ID (a group of comment IDs for friction).
pub(super) struct Item(pub String, pub Value);

/// The daily mutation run's test review as last reported, so that main reads it once a day;
/// a missing or expired reading says so instead of passing for "nothing to judge".
pub(super) fn test_review(db: &Connection) -> Result<String> {
    // Freshness is the board's own rule, so the retro and the board never disagree.
    let readings = super::super::readings::all(db)?;
    let line = |subject: &str| match readings
        .iter()
        .filter(|c| c.subject == subject)
        .max_by_key(|c| &c.observed_at)
    {
        None => "관측되지 않았습니다".to_owned(),
        Some(c) if c.stale => format!("만료된 읽기 ({}): {}", c.observed_at, c.summary),
        Some(c) => format!("{} ({}): {}", c.reported.name(), c.observed_at, c.summary),
    };
    Ok(format!(
        "일일 테스트 검토\n- {}\nOverlord 양방향 점검\n- {}\n메인은 새 변경과 열린 PR을 대조하고 도입·독립 기여·보류 근거를 남기세요. 미관측이면 양쪽을 직접 확인하세요.",
        line("mutation test review"),
        line("Overlord exchange")
    ))
}

pub(super) fn details(
    mut body: String,
    sections: [(&str, &str, &[Item]); 5],
    footer: &str,
    post: &str,
    mut omitted: Value,
) -> (String, Option<Value>) {
    let sources = format!(
        "\n생략한 기록은 ac workspace show ENDPOINT CREDENTIAL_FILE → comments[] 중 id={post}의 retro_omitted에서 ID로 찾으세요.\n- tasks, assessments, reports → journal.tasks[] 및 해당 하위 기록\n- answers → questions[].answer, promises → promises[].id, friction → 원인별 댓글 ID 목록. 댓글은 comments[].id로 조회 (수정 시 amended.original)"
    );
    let sections = sections.map(|(key, name, items)| {
        let heading = if items.is_empty() {
            format!("\n{name}\n- 해당 기록 없음")
        } else {
            format!("\n{name} · 총 {}건", items.len())
        };
        (key, heading, items)
    });
    let headings: usize = sections
        .iter()
        .map(|(_, heading, items)| heading.len() + format!("\n- {}건 생략", items.len()).len())
        .sum();
    let mut room =
        (10 * 1024usize).saturating_sub(body.len() + headings + footer.len() + sources.len());
    for (key, heading, items) in sections {
        body.push_str(&heading);
        let mut skipped = Vec::new();
        for Item(item, id) in items {
            let size = item.len() + 5 + 2 * item.matches('\n').count();
            if size > room {
                skipped.push(id);
                continue;
            }
            body.push_str("\n- ");
            body.push_str(item);
            room -= size;
        }
        if !skipped.is_empty() {
            body.push_str(&format!("\n- {}건 생략", skipped.len()));
            omitted[key] = json!(skipped);
        }
    }
    let has_omissions = omitted != json!({});
    if has_omissions {
        body.push_str(&sources);
    }
    body.push_str(footer);
    (body, has_omissions.then_some(omitted))
}
