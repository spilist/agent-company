use super::{ACTION_CUES, IMPERATIVE_CHOICE_CUES};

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
