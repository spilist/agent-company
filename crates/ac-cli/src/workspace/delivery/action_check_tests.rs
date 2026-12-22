use super::text::strong_matches;
use super::*;

fn cases() -> Value {
    serde_json::from_str(include_str!("../fixtures/commander_action_cases.json")).unwrap()
}

#[test]
fn threshold_on_real_decisions_api_probabilities_has_measured_precision_recall_and_cost() {
    let data = cases();
    assert_eq!(
        data["evaluation"]["instructions"].as_str().unwrap(),
        super::super::COMMANDER_ACTION_JUDGE
    );
    assert_eq!(
        data["evaluation"]["threshold"].as_f64().unwrap(),
        super::super::COMMANDER_ACTION_THRESHOLD
    );
    let threshold = data["evaluation"]["threshold"].as_f64().unwrap();
    assert!(threshold > 0.19 && threshold < 0.27);
    let mut total_tokens = 0u64;
    for set in ["today", "holdout"] {
        let (mut tp, mut fp, mut tn, mut fn_) = (0, 0, 0, 0);
        for case in data["cases"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["set"] == set)
        {
            let expected = case["label"].as_str().unwrap();
            let probability = case["probability"].as_f64().unwrap();
            total_tokens += case["usage"]["input_tokens"].as_u64().unwrap();
            let required = probability >= threshold;
            if expected == "negative" {
                if required {
                    fp += 1;
                } else {
                    tn += 1;
                }
            } else if required {
                tp += 1;
            } else {
                fn_ += 1;
            }
        }
        let precision = tp as f64 / (tp + fp).max(1) as f64;
        let recall = tp as f64 / (tp + fn_).max(1) as f64;
        eprintln!(
            "{set}: threshold={threshold} TP={tp} FP={fp} TN={tn} FN={fn_} precision={precision:.3} recall={recall:.3}"
        );
        assert_eq!((fp, fn_), (0, 0), "{set} confusion");
        assert_eq!(precision, 1.0);
        assert_eq!(recall, 1.0);
    }
    let cost = total_tokens as f64 * 0.10 / 1_000_000.0;
    eprintln!(
        "evaluation input_tokens={total_tokens} cost_usd={cost:.6} model={} prompt_limit_bytes={}",
        data["evaluation"]["model"].as_str().unwrap(),
        crate::decisions::INPUT_LIMIT
    );
    assert_eq!(total_tokens, 10329);
}

#[test]
fn guard_and_local_segment_helpers_are_measured() {
    let data = cases();
    let (mut accepts, mut rejects) = (0, 0);
    for case in data["guard_cases"].as_array().unwrap() {
        let text = case["text"].as_str().unwrap();
        let expected = case["label"].as_str().unwrap() == "reject";
        let got = reserved_for_main(text);
        if got == expected {
            if expected {
                rejects += 1;
            } else {
                accepts += 1;
            }
        } else {
            eprintln!(
                "GUARD MISS {} expected reject={expected} got={got}",
                case["id"]
            );
        }
    }
    eprintln!(
        "guard: accepts={accepts} rejects={rejects} total={}",
        data["guard_cases"].as_array().unwrap().len()
    );
    assert_eq!((accepts, rejects), (4, 3));
    let text = "Tailscale 접근 규칙에 한 줄을 추가해 주세요.\nGrok Bot 등록도 해 주세요.";
    assert_eq!(segments(text).len(), 2);
    let p2 = data["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "P2")
        .unwrap()["text"]
        .as_str()
        .unwrap();
    assert!(
        segments(p2).len() >= 2,
        "both numbered commander actions are extracted"
    );
    let p3 = data["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "P3")
        .unwrap()["text"]
        .as_str()
        .unwrap();
    assert!(requests_action(
        "Tailscale 접근 규칙에 한 줄을 추가해 주세요."
    ));
    assert!(requests_action("peer-b Codex 전환을 정해 주세요."));
    assert!(requests_action("Choose the fallback provider."));
    assert!(requests_action("1. Choose the fallback provider."));
    assert!(requests_action(p3));
    assert!(!requests_action(
        "I checked which provider timed out; nothing to do."
    ));
    assert!(!requests_action("어느 쪽이 문제인지 확인했다. 할 일 없다."));
    assert!(!requests_action(
        "I will choose the fallback provider later; nothing to do."
    ));
    assert!(!requests_action("괜찮으신지 확인했습니다. 할 일 없다."));
    assert!(!requests_action("검토 pass와 설치 결정을 기록했습니다."));
    assert!(!requests_action("사령관이 하실 일은 없습니다."));
    assert!(!requests_action("지금은 사령관이 하실 것이 없습니다."));
    assert!(!requests_action("사령관이 하실 일은 없어요."));
    assert!(!requests_action("사령관이 하실 일은 없음."));
    assert!(requests_action(
        "사령관이 하실 일은 Grok Bot 등록입니다. 다른 작업은 없습니다."
    ));
    assert!(requests_action(
        "Grok Bot을 등록해 주세요. 사령관이 하실 일은 두 가지입니다."
    ));
    assert!(requests_action(
        "사령관이 하실 일은 다음 단계에서 Grok Bot을 등록하는 것 같습니다."
    ));
    assert!(!requests_action("사령관이 하실 일은 현재 없습니다."));
    assert!(requests_action(
        "사령관이 하실 일은 한 가지입니다. Grok Bot 등록입니다."
    ));
    assert!(requests_action(
        "사령관이 하실 일은 두 가지가 있습니다: Grok Bot 등록과 규칙 추가"
    ));
    let statement = "사령관이 하실 일은 Grok Bot 등록입니다.";
    let found = segments(statement);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, Kind::Action);
    assert_eq!(found[0].1, statement);
    let p1 = data["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "P1")
        .unwrap()["text"]
        .as_str()
        .unwrap();
    let found = segments(p1);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found
            .iter()
            .all(|(_, segment)| !segment.contains("두 가지입니다")),
        "the list heading is not a request: {found:?}"
    );
    let honorific = p1.replace(
        "사령관이 하실 일은 두 가지입니다.",
        "사령관께서 하실 일은 두 가지입니다.",
    );
    let found = segments(&honorific);
    assert_eq!(found.len(), 2, "{found:?}");
    let honorific_nim = p1.replace(
        "사령관이 하실 일은 두 가지입니다.",
        "사령관님이 하실 일은 이렇습니다.",
    );
    let found = segments(&honorific_nim);
    assert_eq!(found.len(), 2, "{found:?}");
    let honorific_next = p1.replace(
        "사령관이 하실 일은 두 가지입니다.",
        "사령관께서 하실 일은 다음 두 가지입니다:",
    );
    let found = segments(&honorific_next);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(
        segments("배포 지역을 선택해 주세요.")[0].0,
        Kind::Choice,
        "an explicit selection request with choices is a choice, not an action"
    );
    assert!(strong_matches(
        "Tailscale 접근 규칙에 한 줄을 추가해 주세요.",
        "Tailscale 접근 규칙에 한 줄을 추가해 주세요. Tailscale 콘솔에서 한 줄 추가"
    ));
    assert!(!strong_matches(
        "장치 B에 로그인해 주세요.",
        "장치 A에 로그인해 주세요. 장치 A에서 ac 로그인"
    ));
    assert!(!strong_matches(
        "peer-b에 로그인해 주세요.",
        "peer-a에 로그인해 주세요. peer-a에서 ac 로그인"
    ));
    assert!(!strong_matches(
        "운영 서버에 로그인해 주세요.",
        "개발 서버에 로그인해 주세요. 개발 서버에서 로그인"
    ));
    assert!(!strong_matches(
        "peer-b에 로그인해 주세요.",
        "장치 B에 로그인해 주세요. 장치 B에서 로그인"
    ));
    assert!(strong_matches(
        "A line to the Tailscale rule.",
        "Add a line to the Tailscale rule."
    ));
}

#[test]
fn a_line_that_says_nothing_is_left_is_not_a_request_in_any_markup() {
    for text in [
        "**하실 일은 없습니다.**",
        "- 하실 일은 없습니다.",
        "1. 하실 일은 없습니다.",
        "현재 하실 일은 없습니다.",
        "사령관님께서 하실 일은 없습니다.",
        "- **현재 사령관님께서 하실 일은 없습니다.**",
        "하실 일은 현재 없습니다.",
    ] {
        assert!(!requests_action(text), "{text}");
    }
    for text in [
        "**하실 일은 없습니다. 콘솔에서 키를 등록해 주세요.**",
        "- 현재 하실 일은 없습니다만 콘솔에서 키를 등록해 주세요.",
        "사령관이 하실 일:\n- 대기 중인 승인 요청을 취소합니다.",
    ] {
        assert!(requests_action(text), "{text}");
    }
}

#[test]
fn a_cancellation_named_as_the_commanders_task_is_not_a_withdrawal() {
    for text in [
        "하실 일: 콘솔에서 대기 중인 승인 요청을 취소합니다.",
        "**하실 일:** 콘솔에서 대기 중인 승인 요청을 취소합니다.",
        "사령관님께서 하실 일: 콘솔에서 대기 중인 승인 요청을 취소합니다.",
    ] {
        assert!(requests_action(text), "{text}");
    }
    assert!(!requests_action("앞의 요청은 취소합니다."));
}
