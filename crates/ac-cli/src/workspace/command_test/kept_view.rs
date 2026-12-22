// Views the server keeps built, read over HTTP while no wait hides an older answer.
use super::*;

#[test]
fn a_kept_view_is_its_readers_own_and_always_holds_what_that_reader_wrote() {
    let mut w = Workspace::new();
    fs::write(w.directory.path().join("view-wait"), "0").unwrap();
    w.stop();
    w.start();
    let main = start(&w);
    let read = |actor: &str, view: &str| {
        let mut response = w
            .http
            .get(format!("{}/api/state", w.endpoint))
            .header("Authorization", w.authorization(actor))
            .header("AC-View", view)
            .call()
            .unwrap();
        let old = response.headers().contains_key("ac-stale");
        let body: Value = response.body_mut().read_json().unwrap();
        assert_eq!(body["actor"], actor);
        (old, body)
    };
    let holds = |view: &Value, id: &str| {
        let comments = view["comments"].as_array().unwrap();
        comments.iter().any(|comment| comment["id"] == id)
    };
    let say = |key: &str, actor: &str| {
        let body = json!({"operation":"comment","thread":main,"body":key});
        w.apply(key, actor, body);
    };
    for view in ["first", "board"] {
        read("commander", view);
        read("worker-a", view);
    }
    for round in 0..3 {
        let (theirs, own) = (format!("theirs-{round}"), format!("own-{round}"));
        say(&theirs, "worker-a");
        let (old, board) = read("commander", "board");
        // Without a wait the held answer comes back, and says that it is the older one.
        assert!(old || holds(&board, &theirs));
        say(&own, "commander");
        let (_, board) = read("commander", "board");
        assert!(holds(&board, &own) && holds(&board, &theirs));
        // A draft reaches the store by another route than a request.
        let id = format!("0f8fad5b-d9cb-469f-a165-7086772895{round}e");
        let kept = w
            .http
            .put(format!("{}/api/drafts/{id}", w.endpoint))
            .header("Authorization", w.authorization("commander"))
            .send_json(json!({"revision":0,"command":{"operation":"comment","thread":main,"body":"Not sent"}}))
            .unwrap();
        assert_eq!(kept.status().as_u16(), 200);
        let (_, first) = read("commander", "first");
        assert_eq!(first["written"], round + 1);
    }
    // A page opened at an address looks for it once, in the first board it reads.
    let task = create_work(&w, &main).1;
    read("commander", "board");
    let asked = question(&w, &task, "commander");
    w.apply("asked", "worker-a", asked);
    let address = format!("{}/ac/main/{task}?decision=asked", w.endpoint);
    let page = w.http.get(address).header("Accept", "text/html").call();
    assert_eq!(page.unwrap().status().as_u16(), 200);
    let (_, board) = read("commander", "board");
    let questions = board["questions"].as_array().unwrap();
    assert!(questions.iter().any(|question| question["id"] == "asked"));
}
