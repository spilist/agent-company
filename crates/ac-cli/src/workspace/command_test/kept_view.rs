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
        assert!(old || holds(&board, &theirs));
        say(&own, "commander");
        let (_, board) = read("commander", "board");
        assert!(holds(&board, &own) && holds(&board, &theirs));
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
    let task = create_work(&w, &main).1;
    for reader in ["commander", "worker-a"] {
        read(reader, "board");
    }
    let asked = question(&w, &task, "commander");
    w.apply("asked", "worker-a", asked);
    let address = format!("{}/ac/main/{task}?decision=asked", w.endpoint);
    let page = w.http.get(address).header("Accept", "text/html").call();
    assert_eq!(page.unwrap().status().as_u16(), 200);
    for reader in ["worker-a", "commander"] {
        let (_, board) = read(reader, "board");
        let questions = board["questions"].as_array().unwrap();
        assert!(questions.iter().any(|question| question["id"] == "asked"));
    }
}

struct Page<'a> {
    w: &'a Workspace,
    views: Vec<Vec<(&'a str, &'a str)>>,
    tags: Vec<String>,
}

impl Page<'_> {
    fn poll(&mut self) -> Vec<(u16, Value)> {
        let mut answers = Vec::new();
        for (view, tag) in self.views.iter().zip(&mut self.tags) {
            let mut request = self
                .w
                .http
                .get(format!("{}/api/state", self.w.endpoint))
                .header("Authorization", self.w.authorization("commander"))
                .header("accept-encoding", "identity")
                .header("if-none-match", tag.as_str());
            for (name, value) in view {
                request = request.header(*name, *value);
            }
            let mut response = request.call().unwrap();
            assert!(!response.headers().contains_key("ac-stale"));
            let next = response.headers()["etag"].to_str().unwrap().to_owned();
            let status = response.status().as_u16();
            assert_eq!(status == 304, next == *tag);
            let body = response.body_mut().read_to_vec().unwrap();
            answers.push((status, serde_json::from_slice(&body).unwrap_or_default()));
            *tag = next;
        }
        answers
    }

    fn statuses(&mut self) -> Vec<u16> {
        self.poll().into_iter().map(|answer| answer.0).collect()
    }

    fn settle(&mut self) {
        for _ in 0..30 {
            let delivery = &self.w.show()["delivery"]["receivers"];
            let seen = delivery.as_array().is_some_and(|rows| !rows.is_empty());
            if self.statuses().iter().all(|status| *status == 304) && seen {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        panic!("an idle workspace kept changing its page answers");
    }
}

fn condition(view: &Value) -> &Value {
    let rows = view["conditions"].as_array().unwrap();
    rows.iter().find(|row| row["subject"] == "build").unwrap()
}

#[test]
fn a_page_downloads_a_change_it_shows_and_nothing_for_a_repeated_report() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let other = json!({"operation":"discuss","target":{"kind":"main"},"body":"A separate matter","session":null});
    let other = w.apply("other", "commander", other);
    let other = other["result"]["thread"].as_str().unwrap();
    let goal = format!("mission:{mission}");
    let refresh = [("ac-view", "board"), ("ac-refresh", "1")];
    let mut page = Page {
        w: &w,
        views: vec![
            vec![("ac-view", "first")],
            vec![("ac-view", "board")],
            vec![refresh[0], refresh[1], ("ac-scope", &goal)],
        ],
        tags: vec!["none".into(); 3],
    };
    let report = |key: &str, summary: &str| {
        let readings = json!([{"subject":"build","level":"attention","summary":summary}]);
        let body = json!({"operation":"observe","valid_seconds":600,"readings":readings});
        w.apply(key, "worker-a", body);
    };
    report("report", "Broken");
    page.settle();
    let sequence = || condition(&w.show())["report_sequence"].as_u64().unwrap();
    let mut last = sequence();
    let screen = |thread: &str, tag: &str, base: &str| {
        w.http
            .get(format!("{}/api/state", w.endpoint))
            .header("Authorization", w.authorization("commander"))
            .header("AC-View", "board")
            .header("AC-Refresh", "1")
            .header("AC-Thread", thread)
            .header("If-None-Match", tag)
            .header("AC-Base", base)
            .call()
            .unwrap()
    };
    let from = |tag: &str, base: &str| screen("", tag, base);
    let whole = from("none", "none");
    let named = |name: &str| whole.headers()[name].to_str().unwrap();
    let (tag, base) = (named("etag"), named("ac-base"));
    for round in 0..17 {
        report(&format!("same-{round}"), "Broken");
        assert!(sequence() > last);
        last = sequence();
        assert_eq!(page.statuses(), [304, 304, 304], "round {round}");
        let again = from(tag, base);
        assert_eq!(again.status().as_u16(), 304);
        assert_ne!(again.headers()["ac-base"], base);
    }
    for round in 0..9 {
        report(&format!("other-{round}"), &format!("Broken at {round}"));
        assert_eq!(page.statuses(), [200, 200, 200], "round {round}");
        let whole = from("none", "none");
        let now = whole.headers()["ac-base"].to_str().unwrap();
        assert_eq!(from("none", now).headers()["ac-base"], now);
    }
    let looked = w.show_in_view("commander", "look");
    assert!(condition(&looked)["observed_at"].is_string());
    report("worse", "Broken in two places");
    let changed: Value = from(tag, base).body_mut().read_json().unwrap();
    assert!(changed["change"].is_object(), "the whole board came again");
    let answers = page.poll();
    for (status, body) in &answers {
        assert_eq!(*status, 200);
        let attention = &body["home"]["stalled"]["attention"];
        assert_eq!(*attention, json!(["build · Broken in two places"]));
    }
    for (_, body) in &answers[1..] {
        assert_eq!(condition(body)["summary"], "Broken in two places");
        assert_eq!(condition(body).get("observed_at"), None);
    }
    let say = |key: &str, thread: &str| {
        let body = json!({"operation":"comment","thread":thread,"body":key});
        w.apply(key, "worker-a", body);
    };
    say("answered", other);
    page.settle();
    say("elsewhere", other);
    let seen = page.statuses();
    assert_eq!(seen[1..], [200, 304]);
    say("here", &task);
    assert_eq!(page.statuses()[1..], [200, 200]);
    let threads: Vec<String> = (0..16)
        .map(|n| {
            let text = format!("Screen {n} {}", "long ".repeat(200));
            let body =
                json!({"operation":"discuss","target":{"kind":"main"},"body":text,"session":null});
            let made = w.apply(&format!("screen-{n}"), "commander", body);
            made["result"]["thread"].as_str().unwrap().to_owned()
        })
        .collect();
    page.settle();
    let whole = from("none", "none");
    let named = |name: &str| whole.headers()[name].to_str().unwrap();
    let (tag, base) = (named("etag"), named("ac-base"));
    let others: std::collections::HashSet<_> = threads
        .iter()
        .map(|thread| screen(thread, "none", "none").headers()["ac-base"].clone())
        .collect();
    assert_eq!(others.len(), 16);
    let again = from(tag, base);
    assert_eq!(again.status().as_u16(), 304);
    assert_eq!(again.headers()["ac-base"], base);
    report("last", "Broken in three places");
    let changed: Value = from(tag, base).body_mut().read_json().unwrap();
    assert!(
        changed["change"].is_object(),
        "the pushed-out base was not kept again"
    );
}

#[test]
fn a_page_reads_again_after_its_own_reader_wrote_even_when_the_content_returned() {
    let w = Workspace::new();
    let main = start(&w);
    let mut page = Page {
        w: &w,
        views: vec![vec![("ac-view", "first")], vec![("ac-view", "board")]],
        tags: vec!["none".into(); 2],
    };
    page.settle();
    let draft = |body: Option<Value>| {
        let id = "0f8fad5b-d9cb-469f-a165-7086772895aa";
        let url = format!("{}/api/drafts/{id}", w.endpoint);
        let authorization = w.authorization("commander");
        let answer = match body {
            Some(body) => w
                .http
                .put(url)
                .header("Authorization", authorization)
                .send_json(body),
            None => w
                .http
                .delete(format!("{url}?revision=1"))
                .header("Authorization", authorization)
                .call(),
        };
        assert!(answer.unwrap().status().is_success());
    };
    draft(Some(
        json!({"revision":0,"command":{"operation":"comment","thread":main,"body":"Written here"}}),
    ));
    draft(None);
    let answers = page.poll();
    assert_eq!((answers[0].0, answers[1].0), (200, 200));
    assert_eq!(answers[1].1["drafts"], json!([]));
    page.settle();
}
