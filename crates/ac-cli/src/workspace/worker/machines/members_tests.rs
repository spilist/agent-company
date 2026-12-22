use super::*;
use crate::workspace::worker::{generated::Progress, progress::Member};
use serde_json::json;

const MIN: u64 = 60_000;

fn journal(current: &str, owner: &str) -> Journal {
    let basis = json!({"mission_revision":1,"revision":1,"generation":1});
    Journal {
        schema: "fixture",
        store: String::new(),
        observed_at: String::new(),
        missions: vec![],
        outcomes: Vec::new(),
        entries: vec![],
        tasks: vec![
            serde_json::from_value(json!({
                "id":"t", "mission":"m","state":{"revision":1,"generation":1,"phase":"running"},
                "current_sortie":current,"revisions":[],"assessments":[],"reports":[],
                "sorties":[{"id":"old","owner":"w1","basis":basis,"recorded_at":"0"},
                           {"id":"new","owner":owner,"basis":basis,"recorded_at":"1"}]
            }))
            .unwrap(),
        ],
    }
}

fn member(name: Option<&str>, sortie: Option<&str>, sampled: u64, advanced: u64) -> Member {
    Member {
        slot: 3,
        agent: Some("claude".into()),
        name: name.map(str::to_owned),
        task: Some("t".into()),
        sortie: sortie.map(str::to_owned),
        kinds: vec![],
        sampled_at: sampled,
        advanced_at: advanced,
        readable: true,
        candidate: false,
    }
}

#[test]
fn a_member_is_judged_at_its_own_sample_and_unknown_once_that_sample_is_stale() {
    let journal = journal("new", "w2");
    let now = 100 * MIN;
    let view = |m: &Member, fresh| member_view(&journal, m, fresh, now).class;
    assert_eq!(
        view(&member(Some("w2"), None, now - MIN, now - 5 * MIN), true),
        Progress::Running
    );
    let quiet = member(Some("w2"), None, now - MIN, now - 25 * MIN);
    assert_eq!(view(&quiet, true), Progress::Candidate);
    let offline = member(Some("w2"), None, now - 10 * MIN, now - 25 * MIN + 10 * MIN);
    assert_eq!(view(&offline, true), Progress::Running);
    let expired = member(Some("w2"), None, now - 21 * MIN, now - 21 * MIN);
    assert_eq!(view(&expired, true), Progress::Unknown);
    assert_eq!(
        view(&quiet, false),
        Progress::Unknown,
        "a stale machine survey"
    );
    let corrupt = member(Some("w2"), None, now - MIN, u64::MAX);
    assert_eq!(view(&corrupt, true), Progress::Unknown);
}

#[test]
fn a_sortie_is_shown_only_while_this_member_holds_it() {
    let now = 100 * MIN;
    let shown = |j: &Journal, m: &Member| member_view(j, m, true, now).sortie;
    let replaced = journal("new", "w2");
    assert_eq!(
        shown(&replaced, &member(Some("w2"), None, now, now)),
        Some("new".into())
    );
    assert_eq!(
        shown(&replaced, &member(Some("w1"), None, now, now)),
        None,
        "an old owner"
    );
    assert_eq!(
        shown(&replaced, &member(None, Some("new"), now, now)),
        Some("new".into())
    );
    assert_eq!(
        shown(&replaced, &member(None, Some("old"), now, now)),
        None,
        "a finished cron turn"
    );
    assert_eq!(shown(&replaced, &member(None, None, now, now)), None);
}

#[test]
fn a_start_survey_never_carries_members_so_an_older_controller_still_reads_it() {
    let survey: Survey =
        serde_json::from_value(json!({"host":"peer","checked_at":1,"agents":{}})).unwrap();
    let sent = serde_json::to_value(&survey).unwrap();
    assert!(sent.get("members").is_none());
}
