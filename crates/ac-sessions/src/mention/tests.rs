use super::{mentions, named};
use crate::source_inventory::generated::Standing;
use rusqlite::{Connection, params};

#[test]
fn a_typed_text_names_its_delivery_through_wrapping_collapsed_whitespace_and_a_cut() {
    let sent = "Agent Company delivery delivery-0123abcd\nConversation t (task).\n";
    assert_eq!(named(sent), ["delivery-0123abcd"]);
    let wrapped = format!("[Pasted text]\n{}", sent.replace(' ', "\n  "));
    assert_eq!(named(&wrapped), ["delivery-0123abcd"]);
    assert_eq!(
        named(
            "<wrapped id=\"f2b2\"> Agent Company delivery delivery-0123abcd Conversation t (task). 3 earlier comm…"
        ),
        ["delivery-0123abcd"]
    );
    assert_eq!(
        named("Agent Company delivery delivery-0123abcd…"),
        ["delivery-0123abcd"]
    );
    assert_eq!(
        named("Agent Company delivery one, Agent Company delivery two. Agent Company delivery one"),
        ["one", "two"]
    );
    assert!(named("Agent Company delivery").is_empty());
    assert!(named("An Agent Company delivery. Later.").is_empty());
}

#[test]
fn standing_is_read_from_the_delivery_table_for_the_asking_session() {
    let directory = tempfile::tempdir().unwrap();
    let texts = [
        "Agent Company delivery mine. Agent Company delivery theirs.".to_owned(),
        "No identity here.".to_owned(),
        "Agent Company delivery pending. Agent Company delivery absent.".to_owned(),
        "Agent Company delivery ownerless.".to_owned(),
    ];
    assert!(!mentions(directory.path(), "provider-1", &texts).unwrap().0);
    let read = || -> Vec<Vec<(String, Standing)>> {
        mentions(directory.path(), "provider-1", &texts)
            .unwrap()
            .1
            .into_iter()
            .map(|row| row.into_iter().map(|m| (m.delivery, m.standing)).collect())
            .collect()
    };
    assert_eq!(read()[0][0], ("mine".to_owned(), Standing::Uncertain));

    let db = Connection::open(directory.path().join("journal.sqlite3")).unwrap();
    assert_eq!(read()[2][1], ("absent".to_owned(), Standing::Uncertain));
    db.execute_batch(concat!(
        "PRAGMA foreign_keys = OFF;",
        include_str!("../../../ac-cli/src/workspace/delivery/schema.sql"),
        include_str!("../../../ac-cli/src/workspace/delivery/overlord.sql")
    ))
    .unwrap();
    for (id, session) in [
        ("mine", Some("provider-1")),
        ("theirs", Some("provider-2")),
        ("ownerless", None),
    ] {
        db.execute(
            "INSERT INTO workspace_deliveries (id, thread, session, generation, document, sent_at) VALUES (?1, 't', 's', 1, json_object('provider_session', ?2), 'now')",
            params![id, session],
        )
        .unwrap();
    }
    assert_eq!(
        read(),
        [
            vec![
                ("mine".to_owned(), Standing::Claimed),
                ("theirs".to_owned(), Standing::Foreign)
            ],
            vec![],
            vec![
                ("pending".to_owned(), Standing::Unrecorded),
                ("absent".to_owned(), Standing::Unrecorded)
            ],
            vec![("ownerless".to_owned(), Standing::Foreign)],
        ]
    );
    assert!(mentions(directory.path(), "provider-1", &texts).unwrap().0);
}

#[test]
fn a_reminder_alone_is_sent_by_ac_and_one_with_added_words_is_not() {
    let directory = tempfile::tempdir().unwrap();
    let header = "Unanswered messages on the workspace page. Reply on each conversation:";
    let line = "- Commander: ac workspace reply 'thread' 'TEXT'";
    let texts = [
        format!("{header}\n{line}\n"),
        format!(
            "\n\n<pasted_content id=\"ba1c\">\n{header}\n{line}\n</pasted_content id=\"ba1c\">\n"
        ),
        format!(
            "Unanswered commander messages on the workspace page. Reply on each conversation:\n{line}"
        ),
        format!("{header} {line}"),
        format!("{header}\n{line}\nWhy does this keep showing?"),
        format!("I saw: {header}"),
    ];
    let (_, found) = mentions(directory.path(), "provider-1", &texts).unwrap();
    let sent: Vec<bool> = found.iter().map(|row| !row.is_empty()).collect();
    assert_eq!(sent, [true, true, true, true, false, false]);
    assert_eq!(found[0][0].standing, Standing::Claimed);
}
