use super::generated;
use serde_json::{Value, json};

/// The occurrence rules are proved in Lean; this only checks that the emitted Rust says the same.
#[test]
fn emitted_duty_rules_match_lean() {
    let mut cases = vec![];
    let mut results = vec![];
    for bits in 0..80u64 {
        let (age, rank) = (bits % 5 + 33, bits * 331 % 7 + 1997);
        let actor = ["worker-a", "controller", "a", "a-occurrence-1"][(bits % 4) as usize];
        let key = [
            generated::duty_key(age, actor),
            generated::duty_key(age, "worker-b"),
            format!("duty-occurrence-{age}-a-occurrence-1"),
            format!("duty-occurrence--{actor}"),
            format!("duty-{actor}"),
            format!("request-{age}"),
            format!("duty-occurrence-{age}{actor}"),
        ][bits as usize % 7]
            .clone();
        let code = [
            0x41, 0x2028, 0x202e, 0x200b, 0x2029, 0x2027, 0x202f, 0xe007f, 0xe0080,
        ][bits as usize * 5 % 9];
        cases.push(json!({"age":age,"rank":rank,"actor":actor,"key":key,"code":code}));
        results.push(json!({
            "kept": generated::kept(age, rank),
            "key": generated::duty_key(age, actor),
            "allowed": generated::key_allowed(actor, &key),
            "hidden": generated::hidden(char::from_u32(code).unwrap()),
        }));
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
