use super::generated;
use serde_json::{Value, json};

/// The occurrence rules are proved in Lean; this only checks that the emitted Rust says the same.
#[test]
fn emitted_duty_rules_match_lean() {
    let seens = [
        (generated::Seen::Ok, "ok"),
        (generated::Seen::Attention, "attention"),
        (generated::Seen::Unknown, "unknown"),
        (generated::Seen::Silent, "silent"),
        (generated::Seen::Absent, "absent"),
    ];
    let mut cases = vec![];
    let mut results = vec![];
    for bits in 0..16u64 {
        let [a, b, c, d] = [0, 1, 2, 3].map(|bit| bits >> bit & 1 == 1);
        for (seen, name) in seens {
            let (age, limit) = (bits * 5843 % 86403, (bits * 331 + name.len() as u64) % 2003);
            cases.push(json!({"flags":[a, b, c, d],"seen":name,"age":age,"limit":limit}));
            let shown = |change| match change {
                generated::Change::None => "Change::None".to_owned(),
                generated::Change::Finish => "Change::Finish".to_owned(),
                generated::Change::Begin(cause) => {
                    format!("Change::Begin(Cause::{cause:?})")
                }
            };
            results.push(json!({
                "change": shown(generated::change(a, seen, b, c)),
                "outage": shown(generated::outage(a, b, c)),
                "owner": generated::owner(a, b, c, d),
                "tell": format!("{:?}", generated::tell(a, b, c)),
                "placed": format!("{:?}", generated::placed(a, b)),
                "label": generated::label(c, generated::placed(a, b)),
                "lasting": generated::lasting(age, limit),
                "settling": generated::settling(age, limit),
                "kept": generated::kept(age, limit),
                "valid": generated::valid_unknown_seconds(age),
                "valid_settle": generated::valid_settle_seconds(age),
            }));
        }
    }
    assert_eq!(
        results,
        crate::test_lean::evaluate_operation::<_, Vec<Value>>(
            "workspace/duty",
            "duty-eval",
            &cases
        )
    );
}
