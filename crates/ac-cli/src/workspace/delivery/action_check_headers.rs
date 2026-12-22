use super::{ACTION_CUES, IMPERATIVE_CHOICE_CUES, INTERROGATIVE_CHOICE_CUES};

const COMMANDER_HEADER_CUES: &[&str] = &["사령관이 하실", "사령관님이 하실", "사령관께서 하실"];

pub(super) fn commander_header(lower: &str) -> bool {
    COMMANDER_HEADER_CUES.iter().any(|cue| lower.contains(cue))
}

pub(super) fn commander_tail(lower: &str) -> Option<String> {
    let cue = COMMANDER_HEADER_CUES
        .iter()
        .find(|cue| lower.contains(**cue))?;
    let after = lower.split_once(*cue)?.1;
    let compact: String = after.chars().filter(|c| c.is_alphanumeric()).collect();
    let rest = ["일은", "것은", "일이", "것이", "일", "것"]
        .iter()
        .find_map(|prefix| compact.strip_prefix(prefix))
        .unwrap_or(compact.as_str());
    Some(rest.to_owned())
}

pub(super) fn commander_no_task(lower: &str) -> bool {
    if !commander_header(lower) {
        return false;
    }
    let Some(rest) = commander_tail(lower) else {
        return false;
    };
    let mut rest = rest.as_str();
    for modifier in [
        "지금은",
        "현재는",
        "아직은",
        "따로는",
        "지금",
        "현재",
        "아직",
        "따로",
        "오늘",
        "당장",
        "이미",
        "더",
    ] {
        if let Some(stripped) = rest.strip_prefix(modifier) {
            rest = stripped;
            break;
        }
    }
    if !["없습니다", "없다", "없어요", "없어", "없음", "없으"].contains(&rest) {
        return false;
    }
    let other_action = ACTION_CUES.iter().any(|cue| {
        !COMMANDER_HEADER_CUES.contains(cue)
            && !matches!(*cue, "하실 일" | "하실 것")
            && lower.contains(cue)
            && !(matches!(*cue, "해 주세요" | "주세요") && lower.contains("정해 주세요"))
    });
    let other_choice = IMPERATIVE_CHOICE_CUES.iter().any(|cue| lower.contains(cue));
    !other_action && !other_choice
}

/// The line without the sentences that say nothing is left to do or, if `cancellable`, take a
/// request back.
pub(super) fn standing(line: &str, cancellable: bool) -> std::borrow::Cow<'_, str> {
    let clears = |sentence: &str| nothing_left(sentence) || cancellable && takes_back(sentence);
    let sentences: Vec<&str> = line.split_inclusive(['.', '!', '?', '。']).collect();
    if !sentences.iter().any(|sentence| clears(sentence)) {
        return line.into();
    }
    let kept: String = sentences
        .into_iter()
        .filter(|sentence| !clears(sentence))
        .collect();
    kept.trim().to_owned().into()
}

fn letters(sentence: &str) -> String {
    let lower = sentence.to_lowercase();
    lower.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The whole sentence says the commander has nothing to do, with no exception or question.
fn nothing_left(sentence: &str) -> bool {
    const WHEN: &[&str] = &[
        "지금은",
        "현재는",
        "아직은",
        "지금",
        "현재",
        "아직",
        "이제",
        "따로",
        "더",
    ];
    const WHO: &[&str] = &["사령관님께서", "사령관께서", "사령관님이", "사령관이"];
    let plain = letters(sentence);
    let skip = |text: &str, words: &[&str]| {
        let rest = words.iter().find_map(|word| text.strip_prefix(word));
        rest.unwrap_or(text).to_owned()
    };
    let rest = skip(&skip(&skip(&plain, WHEN), WHO), WHEN);
    let what = ["하실일은", "하실것은", "할일은", "할일이"];
    let Some(rest) = what.iter().find_map(|what| rest.strip_prefix(what)) else {
        return false;
    };
    let none = skip(rest, WHEN);
    !sentence.contains('?') && ["없습니다", "없다", "없어요", "없음"].contains(&none.as_str())
}

/// Only a sentence that names the request it takes back. `기존 구독을 취소합니다` can be a step
/// for the commander, so a bare cancellation is not enough, and neither is one named as their task.
fn takes_back(sentence: &str) -> bool {
    let lower = sentence.to_lowercase();
    let quoted = ["주세요라고", "주세요라는", "주세요\"라고", "주세요\"라는"];
    let own = quoted
        .iter()
        .fold(lower.clone(), |text, quote| text.replace(quote, ""));
    let asks = ACTION_CUES
        .iter()
        .chain(IMPERATIVE_CHOICE_CUES)
        .chain(INTERROGATIVE_CHOICE_CUES)
        .chain(&[
            "?", "외에", "외엔", "말고", "제외", "빼고", "밖에", "except", "but ",
        ])
        .any(|cue| own.contains(cue));
    let plain = letters(sentence);
    let cancels = (own != lower || lower.contains("요청"))
        && [
            "취소합니다",
            "취소했습니다",
            "취소하겠습니다",
            "철회합니다",
            "철회했습니다",
            "철회하겠습니다",
        ]
        .iter()
        .any(|tail| plain.ends_with(tail));
    let english = [
        "iwithdrawtherequest",
        "iwithdrawmyrequest",
        "iwithdrawthatrequest",
    ]
    .contains(&plain.as_str());
    !asks && (cancels || english)
}

pub(super) fn heading_only(trimmed: &str, lower: &str) -> bool {
    if !commander_header(lower) {
        return false;
    }
    let Some(cue) = COMMANDER_HEADER_CUES
        .iter()
        .find(|cue| lower.contains(**cue))
    else {
        return false;
    };
    let Some((before, _)) = lower.split_once(*cue) else {
        return false;
    };
    if !before.trim().is_empty() {
        return false;
    }
    let Some(rest) = commander_tail(lower) else {
        return false;
    };
    if matches!(
        rest.as_str(),
        "" | "다음"
            | "아래"
            | "다음과같습니다"
            | "아래와같습니다"
            | "다음과같음"
            | "아래와같음"
            | "이렇습니다"
            | "그렇습니다"
    ) {
        return true;
    }
    let rest = rest
        .strip_prefix("다음")
        .or_else(|| rest.strip_prefix("아래"))
        .unwrap_or(&rest);
    if let Some(index) = rest.find("가지") {
        let before = &rest[..index];
        let after = &rest[index + "가지".len()..];
        if !before.is_empty()
            && before
                .chars()
                .all(|c| "한두세네다섯여섯일곱여덟아홉열몇0123456789".contains(c))
            && matches!(
                after,
                "" | "입니다" | "예요" | "가있습니다" | "가있어요" | "가있음"
            )
        {
            return true;
        }
    }
    let _ = trimmed;
    false
}
