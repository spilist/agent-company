use super::{Application, Path, screens};
use crate::{authority, commands, journal, lifecycle, messages, storage};
use rusqlite::Connection;
use serde_json::json;

const AT: &str = "2026-12-19T00:00:00Z";

pub(crate) struct Board {
    dir: tempfile::TempDir,
    pub db: Connection,
}

impl Board {
    pub fn new(tasks: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut db = storage::database(&dir.path().join("journal.sqlite3")).unwrap();
        journal::store::begin(&mut db).unwrap().commit().unwrap();
        let record = |key: &str, command| {
            let request = json!({"key":key,"actor":"commander","command":command});
            let request = serde_json::from_value(request).unwrap();
            lifecycle::record(&db, dir.path(), &request, None).unwrap();
        };
        db.execute_batch(r#"INSERT INTO workspace_threads(id,target_key,target,revision,generation) VALUES('discussion','main','{"kind":"main"}',1,1);"#)
            .unwrap();
        let opened = json!({"key":"opened","actor":"commander","command":{"operation":"comment","thread":"discussion","body":"Land"}});
        let opened = serde_json::from_value(opened).unwrap();
        let source = messages::append_comment(&db, &opened, "discussion", "Land", AT).unwrap();
        record(
            "mission",
            json!({"operation":"mission","title":"Land","intent":"Check","source":source}),
        );
        for task in tasks {
            record(
                task,
                json!({"operation":"task","mission":"mission","mission_revision":1,"title":"Land",
                "requirements":"Check","consumer":"commander","authority":"Fixture"}),
            );
        }
        Self { dir, db }
    }

    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    pub fn app(&self) -> Application<'_> {
        Application {
            root: self.root(),
            execute: |db, root, opening| {
                commands::ask(db, opening)?
                    .admit(db)?
                    .run(db, root, commands::needs_above)
            },
            stage: screens::Stage {
                seed: |_| unreachable!("no comparison is made"),
                node: || unreachable!("no comparison is made"),
            },
        }
    }

    pub fn register(&self, session: &str) {
        authority::register(&self.db, session, "codex", session, session, AT).unwrap();
    }

    pub fn main(&self, session: &str) {
        let commission = json!({"id":"main","issuer":"commander","recorded_at":AT,"role":"main","sessions":[session],"scope":{"kind":"company"},"capabilities":["manage"],
            "source":{"session":"ac.workspace","event":"open","snapshot":"0"},"reason":"Fixture"});
        self.db
            .execute(
                "INSERT INTO workspace_commissions(id,role,document,generation,session) VALUES('main','main',?1,1,?2)",
                [commission.to_string(), session.to_owned()],
            )
            .unwrap();
    }
}
