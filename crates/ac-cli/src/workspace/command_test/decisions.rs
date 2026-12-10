use super::*;

fn decisions(w: &Workspace) -> Value {
    w.show()["decisions"].clone()
}

#[test]
fn level_zero_lists_the_viewers_open_current_questions_oldest_first_with_their_goal() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let other = w.apply("other", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"A separate matter","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    assert_eq!(decisions(&w), json!([]));
    w.apply("first", "worker-a", question(&w, &task, "commander"));
    w.apply("theirs", "worker-a", question(&w, &other, "worker-b"));
    let second = w.apply("second", "worker-a", question(&w, &main, "commander"))["result"].clone();
    let listed = json!([
        {"question":"first","thread":task,"goal":mission,"repository":"ac"},
        {"question":"second","thread":main,"goal":null,"repository":null}
    ]);
    assert_eq!(decisions(&w), listed);
    assert_eq!(inbox(&w, "worker-a")["decisions"], json!([]));
    let standing = |id: &str| thread(&w, id)["status"].clone();
    assert_eq!(standing(&task)["needs_me"], true);
    assert_eq!(standing(&task)["also_needs_me"], false);
    assert_eq!(standing(&other)["needs_me"], false);

    let mut look = frame(&w, &other);
    look["attention"] = json!("commander");
    w.apply("look", "worker-a", look);
    assert_eq!(standing(&other)["also_needs_me"], true);
    assert_eq!(standing(&other)["needs_me"], true);
    assert_eq!(decisions(&w), listed);

    w.apply(
        "changed",
        "commander",
        json!({"operation":"comment","thread":task,"body":"The premise changed."}),
    );
    assert_eq!(w.show()["questions"][0]["state"], "stale");
    assert_eq!(decisions(&w), json!([listed[1]]));
    let mut again = question(&w, &task, "commander");
    again["supersedes"] = json!("first");
    w.apply("first-again", "worker-a", again);
    assert_eq!(w.show()["questions"][0]["state"], "superseded");
    assert_eq!(
        decisions(&w),
        json!([listed[1], {"question":"first-again","thread":task,"goal":mission,"repository":"ac"}])
    );
    w.apply("answer", "commander", json!({"operation":"answer","thread":main,"question":"second","basis":second["response_basis"],"body":"Installation"}));
    assert_eq!(decisions(&w).as_array().unwrap().len(), 1);
    assert_eq!(standing(&main)["needs_me"], false);
}

fn show_as(w: &Workspace, actor: &str) -> Value {
    super::super::success(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "show"])
            .arg(&w.endpoint)
            .arg(w.credential(actor))
            .output()
            .unwrap(),
    )
}

#[test]
fn inbox_and_show_list_the_same_decisions_and_cancelled_work_asks_nothing() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let about = w.apply("about", "commander", json!({"operation":"discuss","target":{"kind":"mission","id":mission},"body":"How far does this goal reach?","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    w.apply("on-goal", "worker-a", question(&w, &about, "commander"));
    w.apply("on-work", "worker-a", question(&w, &task, "commander"));
    w.apply("elsewhere", "worker-a", question(&w, &main, "worker-b"));
    assert_eq!(
        decisions(&w),
        json!([
            {"question":"on-goal","thread":about,"goal":mission,"repository":"ac"},
            {"question":"on-work","thread":task,"goal":mission,"repository":"ac"}
        ])
    );
    let theirs = json!([{"question":"elsewhere","thread":main,"goal":null,"repository":null}]);
    assert_eq!(show_as(&w, "worker-b")["decisions"], theirs);
    assert_eq!(inbox(&w, "worker-b")["decisions"], theirs);

    cancel(&w, "cancel", &task);
    assert_eq!(w.show()["questions"][1]["state"], "yours");
    assert_eq!(decisions(&w).as_array().unwrap().len(), 1);
    assert_eq!(thread(&w, &task)["status"]["needs_me"], false);
    assert_ne!(thread(&w, &task)["status"]["state"], "your_decision");
}

#[test]
fn a_compressed_state_is_smaller_keeps_its_tag_and_still_answers_not_modified() {
    let w = Workspace::new();
    start(&w);
    let key = fs::read_to_string(w.credential("commander")).unwrap();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let state = |encoding: &str, tag: &str| {
        let mut response = agent
            .get(format!("{}/api/state", w.endpoint))
            .header("authorization", format!("Bearer {}", key.trim()))
            .header("accept-encoding", encoding)
            .header("if-none-match", tag)
            .call()
            .unwrap();
        let header = |name| {
            response
                .headers()
                .get(name)
                .map(|v| v.to_str().unwrap().to_owned())
        };
        let (tag, encoding) = (header("etag").unwrap(), header("content-encoding"));
        let body = response.body_mut().read_to_vec().unwrap();
        (response.status().as_u16(), tag, encoding, body)
    };
    let (status, tag, encoding, plain) = state("identity", "none");
    assert_eq!((status, encoding), (200, None));
    assert_eq!(
        serde_json::from_slice::<Value>(&plain).unwrap()["schema"],
        "ac.workspace.v3"
    );
    let (status, same, encoding, packed) = state("gzip", "none");
    assert_eq!(
        (status, same, encoding.as_deref()),
        (200, tag.clone(), Some("gzip"))
    );
    assert_eq!(packed[..2], [0x1f, 0x8b]);
    assert!(
        packed.len() * 2 < plain.len(),
        "{} of {}",
        packed.len(),
        plain.len()
    );
    let (status, same, _, body) = state("gzip", &tag);
    assert_eq!((status, same, body.len()), (304, tag, 0));
}

#[test]
fn level_zero_draws_each_conversation_on_exactly_one_whiteboard_and_counts_what_has_no_area() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let plain = w.apply("plain", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"A separate matter","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    let view = w.show();
    let list = view["boards"]["list"].as_array().unwrap();
    let keys: Vec<_> = list.iter().map(|b| b["key"].as_str().unwrap()).collect();
    assert_eq!(
        keys,
        [
            format!("mission:{mission}").as_str(),
            "area:ac:conversation",
            "area:ac:board",
            "area:ac:company",
            "area:ac:correctness",
            "area:ac:developer",
            "other"
        ]
    );
    let on = |key: &str| list.iter().find(|b| b["key"] == key).unwrap()["threads"].clone();
    assert_eq!(on(&format!("mission:{mission}")), json!([task]));
    assert_eq!(on("other"), json!([main, plain]));
    assert_eq!(on("area:ac:board"), json!([]));
    let placed: usize = list
        .iter()
        .map(|b| b["threads"].as_array().unwrap().len())
        .sum();
    assert_eq!(placed, view["threads"].as_array().unwrap().len());
    assert_eq!(view["boards"]["no_area"], json!({"goals":1,"threads":3}));
    assert_eq!(list[3]["readings"], json!([]));
    w.apply("observe", "worker-a", json!({"operation":"observe","valid_seconds":600,"readings":[{"subject":"deployment","level":"attention","summary":""}]}));
    let list = w.show()["boards"]["list"].clone();
    assert_eq!(list[3]["readings"], json!(["deployment"]));
    assert_eq!(list[1]["readings"], json!([]));
}
