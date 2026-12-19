use std::collections::BTreeSet;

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

const ANCHOR_STOP: &[&str] = &[
    "a", "i", "I", "to", "in", "of", "on", "at", "or", "is", "be", "it", "as", "by", "do", "if",
    "me", "my", "no", "so", "up", "we", "he", "us", "an", "am",
];

fn push_ascii(out: &mut BTreeSet<String>, raw: &str, labeled: bool) {
    let mut chars = raw.chars();
    let single = chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && chars.next().is_none();
    if single && (labeled || raw.chars().all(|c| c.is_ascii_uppercase())) {
        if raw == "A" && !labeled {
            out.insert("a".to_owned());
        } else {
            out.insert(raw.to_ascii_uppercase());
        }
        return;
    }
    let word = raw.to_ascii_lowercase();
    if !STOP_EN.contains(&word.as_str()) {
        out.insert(word);
    }
}

fn push_non_ascii(out: &mut BTreeSet<String>, raw: &str) {
    let word = raw.to_lowercase();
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

pub(super) fn tokens(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if !chars[index].is_alphanumeric() {
            index += 1;
            continue;
        }
        let start = index;
        let ascii = chars[index].is_ascii();
        while index < chars.len()
            && chars[index].is_alphanumeric()
            && chars[index].is_ascii() == ascii
        {
            index += 1;
        }
        let raw: String = chars[start..index].iter().collect();
        if ascii {
            let mut letters = raw.chars();
            let single =
                letters.next().is_some_and(|c| c.is_ascii_alphabetic()) && letters.next().is_none();
            let attached_left = start > 0
                && (matches!(chars[start - 1], '-' | '_') || !chars[start - 1].is_ascii());
            let attached_right = index < chars.len() && !chars[index].is_ascii();
            push_ascii(&mut out, &raw, single && (attached_left || attached_right));
        } else {
            push_non_ascii(&mut out, &raw);
        }
    }
    out
}

fn anchor(token: &str) -> bool {
    token.is_ascii()
        && (token.chars().any(|c| c.is_ascii_digit())
            || (token.len() <= 2 && !ANCHOR_STOP.contains(&token)))
}

pub(super) fn anchors(text: &str) -> BTreeSet<String> {
    tokens(text)
        .into_iter()
        .filter(|token| anchor(token))
        .collect()
}

pub(super) fn shares_token(text: &str, candidate: &str) -> bool {
    let left = tokens(text);
    let right = tokens(candidate);
    left.iter().any(|token| right.contains(token))
}

pub(super) fn strong_overlap(text: &str, candidate: &str) -> bool {
    let left = tokens(text);
    let right = tokens(candidate);
    let shared = left.intersection(&right).count();
    !left.is_empty() && shared >= 1 && shared * 10 >= left.len() * 9
}

#[cfg(test)]
pub(super) fn strong_matches(text: &str, candidate: &str) -> bool {
    let right = tokens(candidate);
    anchors(text).iter().all(|token| right.contains(token)) && strong_overlap(text, candidate)
}
