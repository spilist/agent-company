use crate::workspace::board::generated::fewer;

fn number(text: &str) -> Option<(u64, &str)> {
    let text = text.trim_start();
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let value = text[..end].parse::<u32>().ok()?;
    Some((value.into(), &text[end..]))
}

fn side(text: &str) -> Option<(u64, u64, &str)> {
    let (seen, rest) = number(text)?;
    let (chances, rest) = number(rest.trim_start().strip_prefix('/')?)?;
    let mut next = rest.chars();
    let longer = matches!(next.next(), Some('.' | ',' | '/'))
        && next.next().is_some_and(|c| c.is_ascii_digit());
    (!longer).then_some((seen, chances, rest))
}

fn sides(evidence: &str) -> Option<[(u64, u64, &str); 2]> {
    let (before, after) = match (evidence.find("->"), evidence.find('→')) {
        (Some(ascii), arrow) if arrow.is_none_or(|at| ascii < at) => evidence.split_once("->")?,
        _ => evidence.split_once('→')?,
    };
    let before = side(before)?;
    let unit = before.2.trim();
    (!unit.contains(|c: char| c.is_ascii_digit())).then_some([before, side(after)?])
}

pub(super) fn reading(evidence: &str) -> Result<(), &'static str> {
    let Some([(before, chances, _), (after, later, rest)]) = sides(evidence) else {
        return Err("횟수를 읽지 못함");
    };
    if before > chances || after > later {
        return Err("횟수가 기회보다 많음");
    }
    let words = rest.trim_start_matches(char::is_alphabetic);
    if !words.contains(char::is_alphanumeric) {
        return Err("횟수 뒤 설명 없음");
    }
    if fewer(chances, later, after * chances, before * later) {
        Ok(())
    } else {
        Err("기회 또는 감소 부족")
    }
}
