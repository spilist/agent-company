use super::*;

#[test]
fn a_real_size_show_keeps_every_instruction() {
    let mut w = Workspace::new();
    let main = crate::conversation::start(&w);
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    // Insert readers in reverse order. Only one of them saw the edit.
    db.execute_batch(&format!(
        "BEGIN;
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<2000)
         INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest)
         SELECT 'filler-'||i,'{main}','commander','filler comment '||i,recorded_at,source,digest
         FROM n,(SELECT * FROM workspace_comments WHERE id='intent');
         INSERT INTO workspace_requests(key,request,receipt)
         SELECT id,json_object('operation','comment','thread',thread,'body',body),'{{}}' FROM workspace_comments WHERE id GLOB 'filler-*';
         INSERT INTO workspace_amendments(id,comment,body,recorded_at,source,digest)
         SELECT 'edit',id,'revised',recorded_at,source,'changed' FROM workspace_comments WHERE id='filler-1';
         INSERT INTO workspace_acknowledgements(session,comment,recorded_at,amendment)
         SELECT 'worker-b',id,recorded_at,0 FROM workspace_comments WHERE id GLOB 'filler-*';
         INSERT INTO workspace_acknowledgements(session,comment,recorded_at,amendment)
         SELECT 'worker-a',id,recorded_at,COALESCE((SELECT sequence FROM workspace_amendments WHERE comment=c.id),0)
         FROM workspace_comments c WHERE id GLOB 'filler-*';
         COMMIT;"
    )).unwrap();
    drop(db);
    let view = success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .env(
                "AC_REPOSITORIES",
                w.directory.path().join("repositories.json"),
            )
            .args(["workspace", "admin-show"])
            .arg(&w.store)
            .output()
            .unwrap(),
    );
    let instructions = view["main_brief"]["instructions"].as_array().unwrap();
    assert_eq!(instructions.len(), 2001);
    assert_eq!(instructions[1]["body"], "revised");
    assert_eq!(instructions[1]["standing"], "uncertain");
    assert_eq!(instructions.last().unwrap()["standing"], "valid");
    let comments = view["comments"].as_array().unwrap();
    let readers = |id: &str| &comments.iter().find(|c| c["id"] == id).unwrap()["acknowledged_by"];
    assert_eq!(readers("intent"), &json!([]));
    assert_eq!(readers("filler-1"), &json!(["worker-a"]));
    assert_eq!(readers("filler-2000"), &json!(["worker-a", "worker-b"]));
    assert!(
        view["delivery"]["pending"].is_array(),
        "the show still carries pending"
    );
}
