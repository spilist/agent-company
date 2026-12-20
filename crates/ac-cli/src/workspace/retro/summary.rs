use super::{Connection, Result};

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

pub(super) fn details(mut body: String, sections: [(&str, &[String]); 5], footer: &str) -> String {
    const SOURCES: &str = "\n생략한 기록은 ac workspace show ENDPOINT CREDENTIAL_FILE에서 확인하세요.\n- 회고 기간의 journal.tasks[].assessments 및 reports, questions[].answer → comments[].id (인정 시 questions[].recognition.recorded_at)\n- 약속은 promises[], PR 마찰은 comments[].body의 ac:friction: 기록";
    let sections = sections.map(|(name, items)| {
        let heading = if items.is_empty() {
            format!("\n{name}\n- 해당 기록 없음")
        } else {
            format!("\n{name} · 총 {}건", items.len())
        };
        (heading, items)
    });
    let headings: usize = sections
        .iter()
        .map(|(heading, items)| heading.len() + format!("\n- {}건 생략", items.len()).len())
        .sum();
    let mut room =
        (10 * 1024usize).saturating_sub(body.len() + headings + footer.len() + SOURCES.len());
    let mut omitted = false;
    for (heading, items) in sections {
        body.push_str(&heading);
        let mut skipped = 0;
        for item in items {
            let size = item.len() + 5 + 2 * item.matches('\n').count();
            if size > room {
                skipped += 1;
                continue;
            }
            body.push_str("\n- ");
            body.push_str(item);
            room -= size;
        }
        if skipped > 0 {
            body.push_str(&format!("\n- {skipped}건 생략"));
            omitted = true;
        }
    }
    if omitted {
        body.push_str(SOURCES);
    }
    body.push_str(footer);
    body
}
