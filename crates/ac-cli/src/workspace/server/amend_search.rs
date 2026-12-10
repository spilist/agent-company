use super::{ApiResult, App, Arc, Query, State, blocking};
use rusqlite::{Connection, params};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub(super) struct Search {
    q: String,
}

pub(super) async fn search(State(app): State<Arc<App>>, Query(search): Query<Search>) -> ApiResult {
    blocking(move || {
        let db = crate::storage::read_database(&app.root.join("journal.sqlite3"))?;
        find(&db, &search.q)
    })
    .await
}

fn find(db: &Connection, query: &str) -> super::Result<Value> {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 200 {
        return Err("Search must contain between 1 and 200 characters".into());
    }
    // FTS5 trigram indexes literal substrings of at least three Unicode characters. Shorter
    // searches fall back to the amendment table; the result limit applies to both paths.
    let indexed = query.chars().count() >= 3;
    let sql = if indexed {
        "SELECT c.thread,c.id,a.id,a.body,a.recorded_at FROM workspace_amendment_search s JOIN workspace_amendments a ON a.sequence=s.rowid JOIN workspace_comments c ON c.id=a.comment WHERE workspace_amendment_search MATCH ?1 AND a.sequence < (SELECT MAX(sequence) FROM workspace_amendments WHERE comment=a.comment) ORDER BY a.sequence DESC LIMIT 101"
    } else {
        "SELECT c.thread,c.id,a.id,a.body,a.recorded_at FROM workspace_amendments a JOIN workspace_comments c ON c.id=a.comment WHERE length(?1)>0 AND a.sequence < (SELECT MAX(sequence) FROM workspace_amendments WHERE comment=a.comment) ORDER BY a.sequence DESC"
    };
    let literal = if indexed {
        format!("\"{}\"", query.to_lowercase().replace('"', "\"\""))
    } else {
        query.to_owned()
    };
    let mut stmt = db.prepare(sql)?;
    let rows = stmt.query_map(params![literal], |r| {
        Ok(json!({
            "thread":r.get::<_,String>(0)?, "message":r.get::<_,String>(1)?,
            "id":r.get::<_,String>(2)?, "body":r.get::<_,String>(3)?, "at":r.get::<_,String>(4)?
        }))
    })?;
    let needle = query.to_lowercase();
    let mut matches = Vec::new();
    for row in rows {
        let item = row?;
        if item["body"]
            .as_str()
            .unwrap_or_default()
            .to_lowercase()
            .contains(&needle)
        {
            matches.push(item);
            if matches.len() == 101 {
                break;
            }
        }
    }
    let truncated = matches.len() > 100;
    matches.truncate(100);
    Ok(json!({"matches":matches,"truncated":truncated}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexes_existing_and_new_intermediate_versions_without_returning_latest() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE workspace_comments(id TEXT,thread TEXT); CREATE TABLE workspace_amendments(sequence INTEGER PRIMARY KEY,id TEXT,comment TEXT,body TEXT,recorded_at TEXT); INSERT INTO workspace_comments VALUES('message','thread'); INSERT INTO workspace_amendments VALUES(1,'first','message','중간 고유 문장','one');").unwrap();
        crate::workspace::return_rules(&db).unwrap();
        db.execute_batch(include_str!("../amend_search.sql"))
            .unwrap();
        db.execute_batch("INSERT INTO workspace_amendments VALUES(2,'second','message','다음 버전 İSTANBUL','two'); INSERT INTO workspace_amendments VALUES(3,'third','message','최종 버전','three');").unwrap();
        let existing = find(&db, "고유 문장").unwrap();
        assert_eq!(existing["matches"][0]["id"], "first");
        assert_eq!(
            find(&db, "다음 버전").unwrap()["matches"][0]["id"],
            "second"
        );
        assert_eq!(
            find(&db, "최종 버전").unwrap()["matches"]
                .as_array()
                .unwrap()
                .len(),
            0
        );
        assert_eq!(find(&db, "고유").unwrap()["matches"][0]["id"], "first");
        assert_eq!(
            find(&db, "i\u{307}stanbul").unwrap()["matches"][0]["id"],
            "second"
        );
        assert_eq!(find(&db, "i\u{307}").unwrap()["matches"][0]["id"], "second");
    }
}
