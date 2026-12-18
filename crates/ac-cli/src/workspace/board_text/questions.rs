use super::{TEXT_CAP, Value, array, drill, item_lines, len, text};
use crate::workspace::board_time::waited;

pub(super) fn append(lines: &mut Vec<String>, view: &Value) {
    // `decisions` is viewer-scoped, so raw question states ride beside it:
    // zero decisions with open questions is lawfully possible and visible.
    let questions = array(&view["questions"]);
    let current: Vec<&Value> = questions
        .iter()
        .filter(|q| q["current"].as_bool() == Some(true))
        .collect();
    let yours = current
        .iter()
        .filter(|q| q["state"].as_str() == Some("yours"))
        .count();
    let waiting = current
        .iter()
        .filter(|q| q["state"].as_str() == Some("waiting"))
        .count();
    lines.push(format!(
        "decisions {} questions current {} yours {} waiting {} commander_pending {} {}",
        len(&view["decisions"]),
        current.len(),
        yours,
        waiting,
        view["commander_pending"].as_u64().unwrap_or(0),
        drill(".decisions")
    ));
    // Per open question: respondent and waited. Never state-filtered, so a
    // worker key still sees the commander-owed question. Oldest first.
    let observed = &view["idle_offer"]["observed_at"];
    let mut open_questions: Vec<Value> = current
        .iter()
        .map(|q| {
            let mut item = (*q).clone();
            item["__waited"] = Value::String(waited(&q["recorded_at"], observed));
            item
        })
        .collect();
    open_questions.sort_by(|a, b| {
        a["recorded_at"]
            .as_str()
            .unwrap_or("zzzz")
            .cmp(b["recorded_at"].as_str().unwrap_or("zzzz"))
    });
    item_lines(
        lines,
        &open_questions,
        ".questions[] | select(.current)",
        TEXT_CAP,
        |q| {
            format!(
                "question {} respondent {} state {} waited {}",
                text(&q["id"]),
                text(&q["respondent"]),
                text(&q["state"]),
                text(&q["__waited"])
            )
        },
    );
    lines.push(format!(
        "owed replies {} {}",
        len(&view["owed_replies"]),
        drill(".owed_replies")
    ));
    let offers = &view["main_brief"]["possible_answers"];
    if len(offers) > 0 {
        lines.push(format!(
            "possible answers {} {} — review for recognize_answer or withdraw_question",
            len(offers),
            drill(".main_brief.possible_answers")
        ));
        item_lines(
            lines,
            array(offers),
            ".main_brief.possible_answers",
            TEXT_CAP,
            |o| {
                format!(
                    "question {} thread {} comment {}",
                    text(&o["question"]),
                    text(&o["thread"]),
                    text(&o["comment"])
                )
            },
        );
    }
}
