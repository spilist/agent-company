use super::*;

#[test]
fn a_worker_key_is_read_only_from_one_plain_line() {
    let document = b"export BARE=sk-1 \nSINGLE='a b'\nDOUBLE=\"c d\" # note\nCOMMENTED=v#x # c\nHALF=sk-\"x\"\nREFERENCE=$OTHER\nTICK=`x`\nESCAPED=\"a\\\"b\"\nMULTI='first\nINSIDE=never'\nEMPTY=\n";
    let read = settings(document).unwrap();
    let one_line = |name: &str| read[name].one_line;
    assert_eq!(one_line("BARE"), Some("sk-1"));
    assert_eq!(one_line("SINGLE"), Some("a b"));
    assert_eq!(one_line("DOUBLE"), Some("c d"));
    assert_eq!(one_line("COMMENTED"), Some("v#x"));
    for unread in ["HALF", "REFERENCE", "TICK", "ESCAPED", "MULTI"] {
        assert!(read[unread].ready, "{unread} is set");
        assert_eq!(one_line(unread), None, "{unread}");
    }
    assert!(!read["EMPTY"].ready && one_line("EMPTY").is_none());
    assert!(!read.contains_key("INSIDE"));
    assert!(names(document, false).unwrap()["MULTI"]);
}

#[test]
fn secret_values_include_multiline_quoted_and_escaped_forms() {
    let document = b"TOKEN='first\nsecond'\nDOUBLE=\"a\\\"b\"\nTICK=`c d`\nPLAIN=bare # note\n";
    assert_eq!(
        decode(document, "TOKEN").unwrap().as_deref(),
        Some("first\nsecond")
    );
    assert_eq!(decode(document, "DOUBLE").unwrap().as_deref(), Some("a\"b"));
    assert_eq!(decode(document, "TICK").unwrap().as_deref(), Some("c d"));
    assert_eq!(decode(document, "PLAIN").unwrap().as_deref(), Some("bare"));
    assert_eq!(decode(document, "MISSING").unwrap(), None);
}

#[test]
fn secret_value_rejects_invalid_targets_and_names() {
    let home = std::env::temp_dir();
    assert_eq!(
        secret_value_at(&home, "../ac", "decisions", "OPENAI_API_KEY")
            .unwrap_err()
            .to_string(),
        "Invalid repository slug or deployment destination"
    );
    assert_eq!(
        secret_value_at(&home, "ac", "../decisions", "OPENAI_API_KEY")
            .unwrap_err()
            .to_string(),
        "Invalid repository slug or deployment destination"
    );
    assert_eq!(
        secret_value_at(&home, "ac", "decisions", "bad name")
            .unwrap_err()
            .to_string(),
        "Invalid .env name"
    );
}
