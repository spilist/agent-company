use super::*;
use base64::{Engine, engine::general_purpose::STANDARD, engine::general_purpose::URL_SAFE_NO_PAD};

const TOKEN: &str = "Fx7/qTz+9mLw=Vb3&kRd2";
const PEM: &str = "-----BEGIN FIXTURE KEY-----\nMIIfixtureAAbbCCddEEff001122\nZZyyXXwwVVuuTTssRRqq334455\n-----END FIXTURE KEY-----";

fn withheld_for(document: &str, inputs: &[Value]) {
    let (_home, home) = with_vault(A);
    vault_mod::import_for_test(&home, SLUG, "forms", document.as_bytes()).unwrap();
    let mock = Mock::start();
    for input in inputs {
        mock.push(Reply::Json(ok_body(0.5)));
        let result = judge(&home, &mock.url, input);
        assert!(mock.seen().is_empty(), "sent: {input}");
        assert!(withheld(result.unwrap_err().as_ref()), "{input}");
    }
}

fn token(text: String) {
    withheld_for(&format!("TOKEN='{TOKEN}'\n"), &[json!(text)]);
}

#[test]
fn a_base64_value_is_not_sent_at_any_offset_or_alphabet() {
    let inputs: Vec<_> = ["", "u", "us", "user:"]
        .iter()
        .flat_map(|before| {
            let plain = format!("{before}{TOKEN} tail");
            [STANDARD.encode(&plain), URL_SAFE_NO_PAD.encode(&plain)]
        })
        .map(|text| json!(format!("Authorization: Basic {text}")))
        .collect();
    withheld_for(&format!("TOKEN='{TOKEN}'\n"), &inputs);
}

#[test]
fn a_url_encoded_value_is_not_sent() {
    token("https://example.test/?t=Fx7%2FqTz%2b9mLw%3DVb3%26kRd2".into());
}

#[test]
fn a_twice_url_encoded_value_is_not_sent() {
    token("t=Fx7%252FqTz%252B9mLw%253DVb3%2526kRd2".into());
}

#[test]
fn a_json_escaped_value_is_not_sent() {
    token(r#"{"t":"\u0046x7\/qTz\u002b9mLw=Vb3\u0026kRd2"}"#.into());
}

#[test]
fn a_value_in_another_letter_case_is_not_sent() {
    token(TOKEN.to_uppercase());
}

#[test]
fn a_value_split_over_lines_is_not_sent() {
    token(format!("> {}\n> {}", &TOKEN[..9], &TOKEN[9..]));
}

#[test]
fn a_value_split_over_messages_is_not_sent() {
    let (one, two) = TOKEN.split_at(10);
    withheld_for(
        &format!("TOKEN='{TOKEN}'\n"),
        &[
            json!([{"text": format!("first half {one}")}, {"text": format!("and the rest is {two}")}]),
            json!([{"text": format!("the end is {two}")}, {"text": format!("after {one}")}]),
        ],
    );
}

#[test]
fn one_line_of_a_multi_line_key_is_not_sent() {
    withheld_for(
        &format!(
            "KEY=\"{PEM}\"\nESCAPED='{}'\n",
            PEM.replace('\n', "\\n").replace("ZZ", "QQ")
        ),
        &[
            json!("see MIIfixtureAAbbCCddEEff001122 here"),
            json!("see ZZyyXXwwVVuuTTssRRqq334455 here"),
            json!("see QQyyXXwwVVuuTTssRRqq334455 here"),
        ],
    );
}

#[test]
fn a_hexadecimal_value_is_not_sent() {
    let hex: String = TOKEN.bytes().map(|byte| format!("{byte:02x}")).collect();
    let inputs = [hex.clone(), hex.to_uppercase()].map(|text| json!(format!("dump {text} end")));
    withheld_for(&format!("TOKEN='{TOKEN}'\n"), &inputs);
}

#[test]
fn a_run_of_twelve_from_a_value_is_not_sent_and_eleven_is_the_stated_limit() {
    let long = "Qm4Zt8Lw2Xc6Vb1Np5Rk";
    let document = format!("TOKEN='{long}'\n");
    withheld_for(&document, &[json!(format!("see {} here", &long[4..16]))]);
    let (_home, home) = with_vault(A);
    vault_mod::import_for_test(&home, SLUG, "forms", document.as_bytes()).unwrap();
    let mock = Mock::start();
    mock.push(Reply::Json(ok_body(0.5)));
    judge(
        &home,
        &mock.url,
        &json!(format!("see {} here", &long[4..15])),
    )
    .unwrap();
    assert_eq!(mock.seen().len(), 1);
}

#[test]
fn a_short_secret_inside_a_longer_value_is_not_sent() {
    let document = "DB='postgres://app:hunter2pw@host/db'\n\
        WORD='mysql://reporter:swordfish@host/db'\n\
        ESCAPED='redis://app:hun%2Fter3pw@host/0'\n\
        ONLY='https://k7m2p9x4@host/repo'\n\
        QUERY='https://host/hook?id=1&token=dolphins'\n\
        DSN='host=db user=app password=lanterns'\n\
        SLASH='amqp://app:pw/walrus9@host/v'\n\
        PAIR='app;b8n3v6c1;eu'\n\
        DOC='{\"client_secret\": \"meadowed\"}'\n";
    let inputs = [
        "hunter2pw",
        "HUNTER2PW",
        "aHVudGVyMnB3",
        "swordfish",
        "reporter",
        "hun/ter3pw",
        "k7m2p9x4",
        "pw/walrus9",
        "dolphins",
        "lanterns",
        "b8n3v6c1",
        "meadowed",
    ]
    .map(|text| json!(format!("the value is {text} there")));
    withheld_for(document, &inputs);
}

#[test]
fn ordinary_words_of_a_longer_value_are_still_sent() {
    let (_home, home) = with_vault(A);
    let document = "DB='https://app:hunter2pw@host/internal/example/database?mode=readonly'\n";
    vault_mod::import_for_test(&home, SLUG, "forms", document.as_bytes()).unwrap();
    let mock = Mock::start();
    mock.push(Reply::Json(ok_body(0.5)));
    let text = json!("the internal database example is readonly");
    judge(&home, &mock.url, &text).unwrap();
    assert_eq!(mock.seen().len(), 1);
}

#[test]
fn a_named_secret_holding_separators_is_not_sent_whole() {
    for (document, text) in [
        (r#"DOC='{"password":"Tr0ub@dor3x"}'"#, "Tr0ub@dor3x"),
        ("DSN='host=db password=Tr0ub;dor3x user=app'", "Tr0ub;dor3x"),
        (
            "QUERY='https://host/hook?token=Tr0ub;dor3x&id=1'",
            "Tr0ub;dor3x",
        ),
        (r#"SPACED='{"api_key" : "wal rus/nine"}'"#, "wal rus/nine"),
    ] {
        withheld_for(
            &format!("{document}\n"),
            &[json!(format!("the value is {text} there"))],
        );
    }
}

#[test]
fn a_url_inside_compact_json_gives_up_its_password() {
    let document = r#"DOC='{"db":"postgres://app:swordfish@host","mail":"ops@host"}'"#;
    withheld_for(
        &format!("{document}\nTWO='amqp://app:sea@horses@host'\n"),
        &[
            json!("the value is swordfish there"),
            json!("the value is sea@horses there"),
        ],
    );
}

#[test]
fn a_word_after_a_name_without_an_assignment_is_still_sent() {
    let (_home, home) = with_vault(A);
    let document = "ONE='https://keys.example.com/settings'\n";
    vault_mod::import_for_test(&home, SLUG, "forms", document.as_bytes()).unwrap();
    let mock = Mock::start();
    mock.push(Reply::Json(ok_body(0.5)));
    judge(&home, &mock.url, &json!("the settings page")).unwrap();
    assert_eq!(mock.seen().len(), 1);
}

#[test]
fn a_twelve_letter_word_of_a_url_path_is_not_sent() {
    withheld_for(
        "ONE='https://keys.example.com/registration'\n",
        &[json!("a key registration step")],
    );
}
