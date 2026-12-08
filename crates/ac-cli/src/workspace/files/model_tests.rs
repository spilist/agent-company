use super::*;
use serde_json::{Value, json};

#[test]
fn generated_file_decisions_and_lifecycle_match_the_lean_evaluator() {
    let requests = [
        Request::Metadata,
        Request::Content(ExpectedVersion::Absent),
        Request::Content(ExpectedVersion::Invalid),
        Request::Content(ExpectedVersion::Different),
        Request::Content(ExpectedVersion::Matching),
    ];
    let mut cases = vec![];
    let mut actual = vec![];
    for bits in 0..32 {
        for facts in 0..8 {
            let b = |i| bits & (1 << i) != 0;
            let f = |i| facts & (1 << i) != 0;
            let a = Access {
                authenticated: b(0),
                exposed_root: b(1),
                allowed_path: b(2),
                confined_handle: b(3),
                supported_entry: b(4),
            };
            let o = generated::observe(f(0), f(1), f(2));
            for (index, r) in requests.iter().enumerate() {
                cases.push(json!({"kind":"read","bits":bits,"reachable":f(0),"present":f(1),"stable":f(2),"request":index}));
                actual.push(json!({"observation":o,"permitted":generated::permitted(a,o,*r),"bytes":generated::bytes_readable(a,o,*r)}));
            }
        }
    }
    for (si, state) in [
        generated::ViewState::Absent,
        generated::ViewState::Reserved,
        generated::ViewState::Active,
    ]
    .iter()
    .enumerate()
    {
        for (ai, action) in [
            generated::ViewAction::Activate,
            generated::ViewAction::Renew,
            generated::ViewAction::Close,
        ]
        .iter()
        .enumerate()
        {
            cases.push(json!({"kind":"view","state":si,"action":ai}));
            actual.push(json!({"next":generated::view_step(*state,*action),"authorizes":generated::view_authorizes(*state)}));
        }
    }
    assert_eq!(
        actual,
        crate::test_lean::evaluate_operation::<_, Vec<Value>>("journal", "files-eval", &cases)
    );
}
