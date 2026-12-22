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
