use super::*;

#[test]
fn a_session_inbox_reads_the_same_board_as_the_whole_workspace() {
    let w = Workspace::new();
    let main = start(&w);
    let mission = create_mission(&w, &main);
    let routed = |key: &str, session: &str| {
        let mut command = work(&w, &main, &mission);
        command["session"] = json!(session);
        w.apply(key, "worker-a", command)["result"]["object"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let mine = routed("mine", "worker-a");
    let theirs = routed("theirs", "worker-b");
    assert_eq!(w.show()["goals"][0]["untouched"], true);
    w.apply("ask-theirs", "worker-a", question(&w, &theirs, "commander"));
    assert_eq!(w.show()["goals"][0]["untouched"], false);
    w.apply("frame", "worker-a", frame(&w, &main));
    cancel(&w, "cancel-mine", &mine);
    w.apply("frame-again", "worker-a", frame(&w, &main));
    w.apply("revise","commander",json!({"operation":"revise","task":theirs,"expected":thread(&w,&theirs)["basis"]["task"]["expected"],"title":"Changed","requirements":"Changed criteria","consumer":"worker-b","reason":"Intent clarified"}));
    let narrowed = crate::overlord::until("main inbox receiver", || {
        let view = inbox(&w, "worker-a");
        (view["main_brief"]["main_receiver"]["session"] == "worker-a").then_some(view)
    });
    let other = inbox(&w, "worker-b");
    let waiting = &narrowed["main_brief"]["waiting_delivery"];
    assert!(!waiting.as_array().unwrap().is_empty());
    let other_waiting = &other["main_brief"]["waiting_delivery"];
    assert_eq!(
        other_waiting.as_array().unwrap().len(),
        waiting.as_array().unwrap().len()
    );
    for (narrow, main) in other_waiting
        .as_array()
        .unwrap()
        .iter()
        .zip(waiting.as_array().unwrap())
    {
        assert_eq!(
            (&narrow["thread"], &narrow["session"], &narrow["count"]),
            (&main["thread"], &main["session"], &main["count"])
        );
        assert!(narrow["messages"].is_null());
        assert!(narrow.get("commander").is_none());
    }
    assert!(
        waiting
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["messages"].is_array())
    );
    assert!(other["main_brief"]["main_receiver"].is_null());
    let other_pending = other["delivery"]["pending"].as_array().unwrap();
    assert!(!other_pending.is_empty());
    assert!(
        other_pending
            .iter()
            .all(|p| p["session"] == "worker-b" && p["messages"].is_array())
    );
    let asked = |goals: &Value| {
        goals[0]["work"].as_array().unwrap().iter().any(|t| {
            t["task"] == theirs.as_str() && t["undecided"] == true && t["title"] == "Changed"
        })
    };
    assert!(asked(&narrowed["goals"]));
    assert!(
        narrowed["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["id"] != theirs.as_str())
    );
    for actor in ["worker-a", "commander"] {
        let whole = super::super::success(
            std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "show"])
                .arg(&w.endpoint)
                .arg(w.credential(actor))
                .output()
                .unwrap(),
        );
        let detailed = whole["main_brief"]["waiting_delivery"].as_array().unwrap();
        assert_eq!(detailed.len(), waiting.as_array().unwrap().len());
        for (here, mine) in detailed.iter().zip(waiting.as_array().unwrap()) {
            assert_eq!(
                (&here["thread"], &here["session"], &here["count"]),
                (&mine["thread"], &mine["session"], &mine["count"])
            );
            let messages = here["messages"].as_array().unwrap();
            assert_eq!(messages.len() as u64, here["count"].as_u64().unwrap());
            assert!(
                messages.iter().all(|m| m["id"].is_string()
                    && m["body"].is_string()
                    && m["digest"].is_string())
            );
        }
        let here = found(&whole, "threads", "id", &main);
        assert_eq!(
            here["interpretation"],
            json!({"frame":"frame-again","current":false})
        );
        assert_eq!(found(&whole, "goals", "mission", &mission)["closed"], false);
        if actor == "worker-a" {
            assert!(
                detailed.iter().map(|row| &row["messages"]).eq(waiting
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|row| &row["messages"]))
            );
            assert_eq!(found(&narrowed, "threads", "id", &main), here);
            assert_eq!(narrowed["goals"], whole["goals"]);
        }
    }
}
