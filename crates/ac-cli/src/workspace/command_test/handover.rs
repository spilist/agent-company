use super::{Workspace, forget_recorded_route, task_thread};
use serde_json::json;

#[test]
fn a_successor_reads_the_outgoing_mains_handover_only_as_the_bound_main() {
    let w = Workspace::new();
    let thread = crate::conversation::start(&w);
    w.apply(
        "handover-a",
        "worker-a",
        json!({"operation":"comment","thread":thread,"handover":true,"body":"Remaining work: start the MacBook timer."}),
    );
    assert!(
        w.show()["main_brief"]["handover"]
            .as_array()
            .unwrap()
            .is_empty(),
        "the commander does not receive main's handover"
    );
    assert!(
        w.show_as("worker-b")["main_brief"]["handover"]
            .as_array()
            .unwrap()
            .is_empty(),
        "another session does not receive the current main's handover"
    );
    w.apply(
        "amend-handover-a",
        "worker-a",
        json!({"operation":"amend","thread":thread,"comment":"handover-a","body":"Remaining work: start the MacBook timer, then read the board."}),
    );
    w.apply(
        "bind-b",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    let view = w.show_as("worker-b");
    let handover = view["main_brief"]["handover"].as_array().unwrap();
    assert_eq!(handover.len(), 1, "{handover:?}");
    assert_eq!(handover[0]["id"], "handover-a");
    assert_eq!(handover[0]["thread"], thread);
    assert_eq!(handover[0]["origin"], "marked");
    assert_eq!(
        handover[0]["body"],
        "Remaining work: start the MacBook timer, then read the board."
    );
    let amended = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|comment| comment["id"] == "handover-a")
        .unwrap();
    assert_eq!(handover[0]["digest"], amended["amended"]["digest"]);
    assert!(
        w.show()["main_brief"]["handover"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        w.show_as("worker-a")["main_brief"]["handover"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    w.apply(
        "handover-b",
        "worker-b",
        json!({"operation":"comment","thread":thread,"handover":true,"body":"B's own handover."}),
    );
    let own = w.show_as("worker-b");
    assert_eq!(
        own["main_brief"]["handover"][0]["id"], "handover-a",
        "the live main does not receive its own handover"
    );
    w.apply(
        "bind-a-again",
        "worker-a",
        crate::conversation::binding(2, "worker-a"),
    );
    let next = w.show_as("worker-a");
    let handover = next["main_brief"]["handover"].as_array().unwrap();
    assert_eq!(handover.len(), 1);
    assert_eq!(handover[0]["id"], "handover-b");
    assert_eq!(handover[0]["body"], "B's own handover.");
    w.apply(
        "revoke-for-vacancy",
        "commander",
        json!({"operation":"revoke_commission","commission":"commission","reason":"Fixture vacancy"}),
    );
    assert!(
        w.show_as("worker-a")["main_brief"]["handover"]
            .as_array()
            .unwrap()
            .is_empty(),
        "a vacant seat exposes no handover"
    );
}

#[test]
fn an_unmarked_last_handover_surfaces_once_and_never_leaks_across_tenures() {
    let w = Workspace::new();
    let thread = crate::conversation::start(&w);
    w.apply(
        "legacy-handover",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Legacy handover in an ordinary comment."}),
    );
    w.apply(
        "later-opinion",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"An opinion note, not a handover.","opinion_only":true}),
    );
    let image = crate::conversation::upload_image(&w)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "later-image-only",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"","images":[image]}),
    );
    let worker_task = w
        .apply(
            "worker-task",
            "commander",
            json!({"operation":"open","title":"Worker task","body":"Not a main-route handover.","requirements":"None.","session":"worker-b","consumer":"commander"}),
        )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let task_view = w.show();
    let worker_thread = task_view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"]["kind"] == "task" && t["target"]["id"] == worker_task)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "later-worker-comment",
        "worker-a",
        json!({"operation":"comment","thread":worker_thread,"body":"Routine note on a worker thread."}),
    );
    w.apply(
        "bind-b",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    let view = w.show_as("worker-b");
    let handover = view["main_brief"]["handover"].as_array().unwrap();
    assert_eq!(handover.len(), 1, "{handover:?}");
    assert_eq!(handover[0]["id"], "legacy-handover");
    assert_eq!(handover[0]["origin"], "last");
    assert_eq!(
        handover[0]["body"],
        "Legacy handover in an ordinary comment."
    );
    w.apply(
        "bind-a-after-silent-b",
        "worker-a",
        crate::conversation::binding(2, "worker-a"),
    );
    assert!(
        w.show_as("worker-a")["main_brief"]["handover"]
            .as_array()
            .unwrap()
            .is_empty(),
        "an earlier tenure's note does not return when the next tenure left none"
    );
}

#[test]
fn relief_with_a_revocation_and_new_commission_still_carries_the_previous_handover() {
    let w = Workspace::new();
    let thread = crate::conversation::start(&w);
    w.apply(
        "handover-before-relief",
        "worker-a",
        json!({"operation":"comment","thread":thread,"handover":true,"body":"Remaining: review the waits."}),
    );
    w.apply(
        "relief-revoke",
        "commander",
        json!({"operation":"revoke_commission","commission":"commission","reason":"Relieve worker-a"}),
    );
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "relief-commission",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["worker-a","worker-b"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":source,"reason":"Relief commission"}),
    );
    w.apply(
        "relief-bind",
        "worker-b",
        json!({"operation":"bind","commission":"relief-commission","generation":0,"session":"worker-b","reason":"Relieve worker-a","evidence":[{"reference":"fixture","observation":"worker-b is enrolled"}]}),
    );
    let view = w.show_as("worker-b");
    let handover = view["main_brief"]["handover"].as_array().unwrap();
    assert_eq!(handover.len(), 1, "{handover:?}");
    assert_eq!(handover[0]["id"], "handover-before-relief");
    w.apply(
        "relief-task",
        "commander",
        json!({"operation":"open","title":"Read the handover","body":"Use the board.","requirements":"Keep the handover visible.","session":null,"consumer":"commander"}),
    );
    let task = w.show()["journal"]["tasks"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let route = format!("state?task={task}");
    let main_task = w.read("worker-b", &route, &[]);
    assert_eq!(
        main_task["main_brief"]["handover"][0]["id"],
        "handover-before-relief"
    );
    let other_task = w.read("worker-a", &route, &[]);
    assert!(
        other_task["main_brief"]["handover"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let look = w.show_in_view("worker-b", "look");
    assert!(
        look["main_brief"].get("handover").is_none(),
        "the look projection does not carry handover bodies"
    );
}

#[test]
fn a_marked_handover_survives_its_thread_being_rerouted_before_relief() {
    let w = Workspace::new();
    let _main_thread = crate::conversation::start(&w);
    w.apply(
        "handover-task-open",
        "commander",
        json!({"operation":"open","title":"Task left for next main","body":"Left work.","requirements":"Keep it visible.","session":null,"consumer":"commander"}),
    );
    let view = w.show();
    let task = view["journal"]["tasks"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let thread = view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"]["kind"] == "task" && t["target"]["id"] == task)
        .unwrap()
        .clone();
    let thread_id = thread["id"].as_str().unwrap().to_owned();
    w.apply(
        "handover-on-task",
        "worker-a",
        json!({"operation":"comment","thread":thread_id,"handover":true,"body":"Continue this task."}),
    );
    w.apply(
        "reroute-handover-thread",
        "commander",
        json!({"operation":"assign","thread":thread_id,"generation":thread["generation"],"expected":thread["basis"]["task"]["expected"],"session":"worker-b","reason":"Worker takes the thread"}),
    );
    w.apply(
        "bind-b-after-reroute",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    let view = w.show_as("worker-b");
    let handover = view["main_brief"]["handover"].as_array().unwrap();
    assert_eq!(handover.len(), 1, "{handover:?}");
    assert_eq!(handover[0]["id"], "handover-on-task");
    assert_eq!(handover[0]["thread"], thread_id);
}

#[test]
fn ordinary_fallback_accepts_explicit_false_flags_and_skips_true_flags() {
    let w = Workspace::new();
    let thread = crate::conversation::start(&w);
    w.apply(
        "false-flags-handover",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Handover with explicit false flags.","opinion_only":false,"request_reply":false}),
    );
    w.apply(
        "bind-after-false-flags",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    let view = w.show_as("worker-b");
    let handover = view["main_brief"]["handover"].as_array().unwrap();
    assert_eq!(handover.len(), 1, "{handover:?}");
    assert_eq!(handover[0]["id"], "false-flags-handover");
    assert_eq!(handover[0]["origin"], "last");

    for (key, extra) in [
        ("true-opinion", json!({"opinion_only": true})),
        ("explicit-handover-false", json!({"handover": false})),
    ] {
        let w2 = Workspace::new();
        let thread2 = crate::conversation::start(&w2);
        let mut command = json!({"operation":"comment","thread":thread2,"body":"Excluded note."});
        for (field, value) in extra.as_object().unwrap() {
            command[field] = value.clone();
        }
        w2.apply(key, "worker-a", command);
        w2.apply(
            "bind-after-excluded",
            "worker-b",
            crate::conversation::binding(1, "worker-b"),
        );
        assert!(
            w2.show_as("worker-b")["main_brief"]["handover"]
                .as_array()
                .unwrap()
                .is_empty(),
            "{key} must be excluded from unmarked handover fallback"
        );
    }
}

#[test]
fn only_the_current_main_on_a_main_route_can_mark_a_handover() {
    let w = Workspace::new();
    let thread = crate::conversation::start(&w);
    w.reject(
        "not-main-handover",
        "worker-b",
        json!({"operation":"comment","thread":thread,"handover":true,"body":"Not main"}),
    );
    let image = crate::conversation::upload_image(&w)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    w.reject(
        "image-only-handover",
        "worker-a",
        json!({"operation":"comment","thread":thread,"handover":true,"body":"","images":[image]}),
    );
    for (key, extra) in [
        ("conflicting-handover", json!({"landing_review":true})),
        ("false-review-handover", json!({"landing_review":false})),
        ("opinion-handover", json!({"opinion_only":true})),
        ("false-opinion-handover", json!({"opinion_only":false})),
        ("reply-handover", json!({"in_reply_to":"intent"})),
        (
            "answer-handover",
            json!({"in_reply_to":"intent","outcome":"answered"}),
        ),
        ("reason-handover", json!({"reason":"Not standalone"})),
        ("request-reply-handover", json!({"request_reply":true})),
        (
            "false-request-reply-handover",
            json!({"request_reply":false}),
        ),
        (
            "digest-handover",
            json!({"in_reply_to":"intent","reply_digest":"digest"}),
        ),
        ("report-handover", json!({"report":"missing-report"})),
    ] {
        let mut command =
            json!({"operation":"comment","thread":thread,"handover":true,"body":"Not standalone"});
        for (field, value) in extra.as_object().unwrap() {
            command[field] = value.clone();
        }
        w.reject(key, "worker-a", command);
    }
    w.apply(
        "bad-task",
        "commander",
        json!({"operation":"open","title":"Not a main route","body":"Body","requirements":"Requirements","session":"worker-b","consumer":"commander"}),
    );
    let view = w.show();
    let task = view["journal"]["tasks"][0]["id"].as_str().unwrap();
    let task_thread = view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"]["kind"] == "task" && t["target"]["id"] == task)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    w.reject(
        "off-route-handover",
        "worker-a",
        json!({"operation":"comment","thread":task_thread,"handover":true,"body":"Not a main route"}),
    );
}

#[test]
fn a_returned_worker_thread_does_not_replace_a_legacy_main_handover() {
    let w = Workspace::new();
    let main_thread = crate::conversation::start(&w);
    w.apply(
        "legacy-main-handover",
        "worker-a",
        json!({"operation":"comment","thread":main_thread,"body":"Legacy handover on the main route."}),
    );
    forget_recorded_route(&w, "legacy-main-handover");
    let task = w.apply(
        "legacy-worker-task",
        "commander",
        json!({"operation":"open","title":"Worker task","body":"Work.","requirements":"None.","session":"worker-b","consumer":"commander"}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let thread = task_thread(&w, &task);
    w.apply(
        "legacy-worker-instruction",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Instruction for the worker."}),
    );
    forget_recorded_route(&w, "legacy-worker-instruction");
    let generation = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread.as_str())
        .unwrap()["generation"]
        .clone();
    w.apply(
        "return-worker-thread",
        "commander",
        json!({"operation":"return_thread","thread":thread,"session":"worker-b","generation":generation}),
    );
    w.apply(
        "bind-b-after-return",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    let view = w.show_as("worker-b");
    let handover = view["main_brief"]["handover"].as_array().unwrap();
    assert_eq!(handover.len(), 1, "{handover:?}");
    assert_eq!(handover[0]["id"], "legacy-main-handover");
    assert_eq!(handover[0]["origin"], "last");
}

#[test]
fn a_later_assignment_does_not_hide_a_legacy_main_routed_handover() {
    let w = Workspace::new();
    let _main_thread = crate::conversation::start(&w);
    let task = w.apply(
        "main-route-task",
        "commander",
        json!({"operation":"open","title":"Main task","body":"Work.","requirements":"None.","session":null,"consumer":"commander"}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let thread = task_thread(&w, &task);
    w.apply(
        "legacy-task-note",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Legacy note on a main-routed task."}),
    );
    forget_recorded_route(&w, "legacy-task-note");
    let current = w.show();
    let row = current["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread.as_str())
        .unwrap()
        .clone();
    w.apply(
        "assign-task-to-worker",
        "commander",
        json!({"operation":"assign","thread":thread,"generation":row["generation"],"expected":row["basis"]["task"]["expected"],"session":"worker-b","reason":"Worker takes over"}),
    );
    w.apply(
        "bind-b-after-assign",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    let view = w.show_as("worker-b");
    let handover = view["main_brief"]["handover"].as_array().unwrap();
    assert_eq!(handover.len(), 1, "{handover:?}");
    assert_eq!(handover[0]["id"], "legacy-task-note");
    assert_eq!(handover[0]["origin"], "last");
}
