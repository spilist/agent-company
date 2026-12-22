use super::*;

fn assert_error(error: &(dyn std::error::Error + 'static), expected: &str) {
    assert_eq!(error.to_string(), expected);
    assert_error_safe(error);
}

fn request_len(input: &Value, questions: &[Value]) -> usize {
    serde_json::to_vec(&json!({"model":MODEL,"input":input,"questions":questions}))
        .unwrap()
        .len()
}

fn question_fitting(input: &Value, total: usize) -> Value {
    let mut question = question();
    let base = request_len(input, std::slice::from_ref(&question));
    question["instructions"] = json!(format!("judge fixture{}", "x".repeat(total - base)));
    question
}

#[test]
fn boundaries_and_question_counts_fail_before_network() {
    let (_home, home) = with_vault(A);
    let mock = Mock::start();
    let count_error = "Decisions request needs between 1 and 400 questions";
    let cap_error = "Decisions request exceeds the 32 KiB cost cap";
    let error = evaluate_at(&home, &mock.url, &json!({"x":1}), NEW, &[]).unwrap_err();
    assert_error(error.as_ref(), count_error);
    let too_many = vec![question(); 401];
    let error = evaluate_at(&home, &mock.url, &json!({"x":1}), NEW, &too_many).unwrap_err();
    assert_error(error.as_ref(), count_error);
    let small = json!({"x":1});
    let exact = question_fitting(&small, INPUT_LIMIT);
    assert_eq!(
        request_len(&small, std::slice::from_ref(&exact)),
        INPUT_LIMIT
    );
    let over = question_fitting(&small, INPUT_LIMIT + 1);
    let error = evaluate_at(&home, &mock.url, &small, NEW, &[over]).unwrap_err();
    assert_error(error.as_ref(), cap_error);
    assert_eq!(mock.seen().len(), 0);
    mock.push(Reply::Json(ok_body(0.5)));
    assert!(evaluate_at(&home, &mock.url, &small, NEW, &[exact]).is_ok());
    assert_eq!(mock.seen()[0].encoded_len, INPUT_LIMIT);
    mock.push(Reply::Json(ok_body(0.5)));
    let max_questions = vec![question(); 400];
    assert!(evaluate_at(&home, &mock.url, &json!({"x":1}), NEW, &max_questions).is_ok());
    assert_eq!(mock.seen().len(), 2);
}

#[test]
fn large_question_fails_before_vault_read_or_network() {
    let mock = Mock::start();
    let small = json!({"x":1});
    let over = question_fitting(&small, INPUT_LIMIT + 1);
    let empty_home = tempfile::tempdir().unwrap();
    let (_vault, home) = with_vault(A);
    for home in [empty_home.path(), home.as_path()] {
        let error =
            evaluate_at(home, &mock.url, &small, NEW, std::slice::from_ref(&over)).unwrap_err();
        assert_error(
            error.as_ref(),
            "Decisions request exceeds the 32 KiB cost cap",
        );
        assert_eq!(mock.seen().len(), 0);
    }
}
