use super::super::{Result, board::generated::Asking, conversation::question, types::QuestionView};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Action,
    Choice,
}

const ACTION_CUES: &[&str] = &[
    "해주세요",
    "해 주세요",
    "해주십시오",
    "해 주십시오",
    "하세요",
    "하십시오",
    "해야 합니다",
    "해야 해요",
    "해야 해",
    "해 주셔야",
    "해주셔야",
    "주셔야",
    "주세요",
    "부탁합니다",
    "부탁드립니다",
    "부탁해요",
    "바랍니다",
    "하실 일",
    "하실 것",
    "하셔야",
    "사령관 몫",
    "사령관이 몫",
    "사령관님 몫",
    "사령관이 직접",
    "사령관께서 직접",
    "사령관님이 직접",
    "사령관이 하실",
    "사령관님이 하실",
    "사령관께서 하실",
    "사령관이 하셔야",
    "사령관이 해주셔야",
    "알려 주세요",
    "알려주세요",
    "넣어 주세요",
    "넣어주세요",
    "추가해 주세요",
    "추가해주세요",
    "등록해 주세요",
    "로그인해 주세요",
    "눌러 주세요",
    "실행해 주세요",
    "보내 주세요",
    "해보세요",
    "해 보세요",
    "해 보십시오",
    "시켜 주세요",
    "판정해 주세요",
    "판정 부탁",
    "승인해 주시면",
    "여시면 됩니다",
    "하시면 됩니다",
    "누르시면 됩니다",
    "실행하시면 됩니다",
    "please ",
    "you need to",
    "you must",
    "you should",
    "kindly ",
];
const IMPERATIVE_CHOICE_CUES: &[&str] = &[
    "정하실",
    "정해 주세요",
    "정해 주실",
    "결정해 주실",
    "선택해 주세요",
    "골라 주세요",
    "답해 주시면",
    "원하시면",
];
const INTERROGATIVE_CHOICE_CUES: &[&str] = &[
    "할까요",
    "어떻게 할",
    "어느 쪽",
    "둘 중",
    "여쭙",
    "괜찮으신지",
    "될까요",
    "일까요",
    "까요?",
    "까요 ",
    "which ",
];
const RESERVED_CUES: &[&str] = &[
    "사령관 몫",
    "사령관이 몫",
    "사령관님 몫",
    "사령관이 직접",
    "사령관님께서 직접",
    "사령관만",
    "사령관이 정하실",
    "only the commander",
];
const MAIN_MARKERS: &[&str] = &[
    "검토 판정",
    "검토 pass",
    "검토를 pass",
    "설치 결정",
    "메인 권한으로",
    "수락했습니다",
    "처리했습니다",
    "설치됐고",
    "기록했습니다",
    "상황 보고",
];
const STOP_EN: &[&str] = &[
    "the",
    "and",
    "for",
    "with",
    "this",
    "that",
    "you",
    "your",
    "from",
    "into",
    "have",
    "will",
    "can",
    "are",
    "not",
    "but",
    "please",
    "need",
    "must",
    "should",
    "commander",
    "and",
    "then",
    "after",
    "before",
    "when",
    "what",
    "which",
    "use",
    "using",
    "add",
    "make",
    "just",
    "only",
    "here",
    "there",
    "they",
    "them",
    "its",
    "our",
    "all",
    "any",
];
const STOP_KO: &[&str] = &[
    "사령", "령관", "관님", "해주", "주세", "세요", "합니", "니다", "필요", "요합", "해요", "하세",
    "시요", "주십", "십시", "시오", "부탁", "드립", "립니", "바랍", "랍니", "생각", "문제", "경우",
    "대해", "대한", "위해", "통해", "하시", "있습", "없습", "그리", "리고", "하지", "하는", "한번",
    "다시", "이거", "그거", "저거", "이것", "그것", "저것", "것을", "것은", "수가", "있어", "없어",
    "그때", "때문", "정도", "하고", "하면", "해서", "에서", "으로", "로는", "와는", "과는", "보다",
    "처럼", "두가", "가지", "같은", "다른", "모든", "아직", "이미", "지금", "오늘", "내일", "관이",
    "관은", "관을", "관도", "관만", "관께", "관에", "님이", "님은", "님을", "님도", "일은", "것은",
    "것을", "것이", "일이", "개를", "개가", "번째", "매우", "아주",
];

pub(super) fn segments(text: &str) -> Vec<(Kind, String)> {
    let mut found = Vec::new();
    let mut carry: Option<Kind> = None;
    let mut section: Option<Kind> = None;
    let mut fence = false;
    for line in text.lines() {
        let raw = line.trim_start();
        if raw.starts_with("```") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        let trimmed = raw.trim_start_matches(['-', '*', '#', '>']).trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_lowercase();
        if raw.starts_with('#') && section.is_none() {
            carry = None;
        }
        let action = ACTION_CUES.iter().any(|cue| {
            lower.contains(cue)
                && !(matches!(*cue, "해 주세요" | "주세요") && lower.contains("정해 주세요"))
        });
        let bare = trimmed.trim_end_matches(['*', '_', '"', '\'', ')', '`', ' ', '\t']);
        let question = bare.ends_with('?')
            || bare.ends_with('？')
            || lower.ends_with("까요")
            || lower.ends_with("까요.");
        let choose_text = trimmed
            .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ')')
            .trim_start()
            .to_lowercase();
        let choose = choose_text.starts_with("choose ");
        let choice = IMPERATIVE_CHOICE_CUES.iter().any(|cue| lower.contains(cue))
            || choose
            || (question
                && INTERROGATIVE_CHOICE_CUES
                    .iter()
                    .any(|cue| lower.contains(cue)));
        let direct = if action {
            Some(Kind::Action)
        } else if choice {
            Some(Kind::Choice)
        } else {
            None
        };
        let numbered = raw.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '*');
        let header = lower.contains("사령관이 하실") || trimmed == "사령관이 하실 것";
        if header && direct.is_some() {
            carry = direct;
            section = direct;
            continue;
        }
        let kind = direct.or(if numbered { carry.or(section) } else { None });
        let Some(kind) = kind else {
            if !numbered && section.is_none() {
                carry = None;
            }
            continue;
        };
        if !tokens(trimmed).is_empty() {
            found.push((kind, trimmed.to_owned()));
        }
        if trimmed.ends_with(':')
            || trimmed.ends_with("것")
            || trimmed.ends_with("입니다.")
            || trimmed.ends_with("입니다")
        {
            carry = Some(kind);
        } else if direct.is_some() && !numbered {
            carry = Some(kind);
            section = Some(kind);
        }
    }
    found
}

#[cfg(test)]
pub(super) fn requests_action(text: &str) -> bool {
    !segments(text).is_empty()
}

pub(super) fn tokens(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for raw in text.split(|c: char| !c.is_alphanumeric()) {
        let word = raw.to_lowercase();
        if word.is_empty() || word.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if word.is_ascii() {
            if word.len() >= 3 && !STOP_EN.contains(&word.as_str()) {
                out.insert(word);
            }
        } else {
            let chars: Vec<char> = word.chars().collect();
            if chars.len() >= 2 {
                for pair in chars.windows(2) {
                    let gram: String = pair.iter().collect();
                    if !STOP_KO.contains(&gram.as_str()) {
                        out.insert(gram);
                    }
                }
            }
        }
    }
    out
}

pub(super) fn matches(text: &str, candidate: &str) -> bool {
    let left = tokens(text);
    let right = tokens(candidate);
    left.iter().any(|token| right.contains(token))
}

fn strong_matches(text: &str, candidate: &str) -> bool {
    let left = tokens(text);
    let right = tokens(candidate);
    if left.is_empty() {
        return false;
    }
    let shared = left.intersection(&right).count();
    shared >= 1 && shared * 3 >= left.len() * 2
}

pub(super) fn evidence_text(view: &QuestionView) -> String {
    let q = &view.question;
    format!("{}\n{}\n{}", q.body, q.steps.join("\n"), q.grounds)
}

pub(super) fn relevance_order(open: &[QuestionView], text: &str) -> Vec<usize> {
    let found = segments(text);
    let text_tokens = tokens(text);
    let mut ranked: Vec<(usize, usize)> = open
        .iter()
        .enumerate()
        .map(|(index, view)| {
            let q_text = question_text(view);
            let evidence = evidence_text(view);
            let shared = text_tokens.intersection(&tokens(&q_text)).count();
            let strong = found
                .iter()
                .filter(|(kind, segment)| {
                    valid_match(*kind, view) && strong_matches(segment, &evidence)
                })
                .count();
            let loose = found
                .iter()
                .filter(|(_, segment)| matches(segment, &q_text))
                .count();
            (strong * 1000 + loose * 100 + shared, index)
        })
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    ranked.into_iter().map(|(_, index)| index).collect()
}

fn strictly_covered(open: &[QuestionView], kind: Kind, segment: &str) -> bool {
    open.iter()
        .any(|view| valid_match(kind, view) && strong_matches(segment, &evidence_text(view)))
}

pub(super) fn all_covered(open: &[QuestionView], text: &str) -> bool {
    let found = segments(text);
    if found.is_empty()
        || !found
            .iter()
            .all(|(kind, segment)| strictly_covered(open, *kind, segment))
    {
        return false;
    }
    let mut fence = false;
    for line in text.lines() {
        let raw = line.trim_start();
        if raw.starts_with("```") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        let trimmed = raw.trim_start_matches(['-', '*', '#', '>']).trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_lowercase();
        if lower.contains("사령관이 하실") || found.iter().any(|(_, segment)| segment == trimmed)
        {
            continue;
        }
        return false;
    }
    true
}

pub(in crate::workspace) fn reserved_for_main(text: &str) -> bool {
    let lower = text.to_lowercase();
    MAIN_MARKERS.iter().any(|marker| lower.contains(marker))
        && segments(text).is_empty()
        && !RESERVED_CUES.iter().any(|cue| lower.contains(cue))
}

pub(super) fn question_text(question: &QuestionView) -> String {
    let q = &question.question;
    format!(
        "{}\n{}\n{}\n{}",
        q.body,
        q.steps.join("\n"),
        q.grounds,
        q.options.join("\n")
    )
}

pub(super) fn open_questions(db: &Connection) -> Result<Vec<QuestionView>> {
    let ids = db
        .prepare("SELECT id FROM workspace_questions WHERE json_extract(document,'$.respondent')='commander' ORDER BY sequence")?
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut open = Vec::new();
    for id in ids {
        let view = question(db, &id, Some("commander"))?;
        if view.state != Asking::Yours {
            continue;
        }
        if let crate::workspace::types::Target::Task { id } =
            super::super::threads::target(db, &view.question.thread)?
        {
            let task: crate::journal::types::Task =
                crate::journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", &id)?;
            if task.state.phase == crate::journal::generated::Phase::Cancelled {
                continue;
            }
        }
        open.push(view);
    }
    Ok(open)
}

fn valid_match(kind: Kind, view: &QuestionView) -> bool {
    let q = &view.question;
    match kind {
        Kind::Action => !q.steps.is_empty() && q.options.iter().any(|option| option == "했다"),
        Kind::Choice => q.options.len() >= 2,
    }
}

pub(super) fn structural_mismatch(open: &[QuestionView], text: &str) -> Option<Value> {
    let found = segments(text);
    for (kind, segment) in &found {
        let matching: Vec<&QuestionView> = open
            .iter()
            .filter(|view| matches(segment, &question_text(view)))
            .collect();
        if !matching.is_empty() && !matching.iter().any(|view| valid_match(*kind, view)) {
            let excerpt: String = segment.chars().take(160).collect();
            return Some(json!({
                "required": true, "matched": false, "kind": format!("{kind:?}").to_lowercase(), "segment": excerpt
            }));
        }
    }
    None
}

pub(super) fn uncovered(open: &[QuestionView], text: &str) -> Option<Value> {
    segments(text).into_iter().find_map(|(kind, segment)| {
        let covered = open
            .iter()
            .any(|view| matches(&segment, &question_text(view)) && valid_match(kind, view));
        (!covered).then(|| {
            json!({
                "required": true, "matched": false, "kind": format!("{kind:?}").to_lowercase(),
                "segment": segment.chars().take(160).collect::<String>()
            })
        })
    })
}

pub(super) fn detail(text: &str, open: &[QuestionView]) -> (String, String) {
    let found = segments(text);
    for (kind, segment) in &found {
        let covered = open
            .iter()
            .any(|view| matches(segment, &question_text(view)) && valid_match(*kind, view));
        if !covered {
            return (
                format!("{kind:?}").to_lowercase(),
                segment.chars().take(160).collect(),
            );
        }
    }
    if let Some((kind, segment)) = found.first() {
        return (
            format!("{kind:?}").to_lowercase(),
            segment.chars().take(160).collect(),
        );
    }
    let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
    ("action".to_owned(), compact.chars().take(160).collect())
}

#[cfg(test)]
#[path = "action_check_tests.rs"]
mod tests;
