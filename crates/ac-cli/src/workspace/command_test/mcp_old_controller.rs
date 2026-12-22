use super::*;

fn scripted(replies: Vec<String>) -> (String, std::thread::JoinHandle<Vec<String>>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let receipt = std::thread::spawn(move || {
        let mut heads = vec![];
        for reply in replies {
            let begin = Instant::now();
            let stream = loop {
                if let Ok((stream, _)) = listener.accept() {
                    break stream;
                }
                assert!(
                    begin.elapsed() < Duration::from_secs(15),
                    "expected request {}",
                    heads.len() + 1
                );
                std::thread::sleep(Duration::from_millis(3));
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut reader = BufReader::new(stream);
            let mut length = 0;
            let mut head = String::new();
            let mut look = false;
            loop {
                let mut line = String::new();
                assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                if head.is_empty() {
                    head = line.trim().to_owned()
                }
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                if line.trim().eq_ignore_ascii_case("ac-view: look") {
                    look = true;
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            if length > 0 {
                head.push_str(
                    serde_json::from_slice::<Value>(&body).unwrap()["method"]
                        .as_str()
                        .unwrap(),
                )
            }
            if look {
                head.push_str(" look")
            }
            heads.push(head);
            let mut stream = reader.into_inner();
            write!(stream,"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",reply.len()).unwrap();
            stream.write_all(reply.as_bytes()).unwrap();
        }
        heads
    });
    (address, receipt)
}

#[test]
fn old_look_while_running_or_before_binding() {
    let mut w = Workspace::new();
    let main = start(&w);
    let owner = crate::duty::conversation(&w, "owner", "worker-b");
    let token = w.directory.path().join("controller.token");
    let old = json!({"threads":[{"id":main}],"journal":{"tasks":[]}}).to_string();
    let mut detailed = json!({"status":{"thread":{"id":main},"frames":[],"interpretations":[],"board":["known"],"viewer":"worker-b"}});
    let old_status = detailed.to_string();
    detailed["status"]["wip"] = json!({"max_open_goals":5,"open_goals":0,"full":false});
    detailed["status"]["open_goals"] = json!([]);
    detailed["status"]["recent_proposals"] = json!([]);
    let good = detailed.to_string();
    let (address, server) = scripted(vec![
        old.clone(),
        old,
        old_status.clone(),
        old_status.clone(),
        old_status,
        good.clone(),
        good,
    ]);
    let endpoint = format!("http://{address}/agent-company");
    let real = std::mem::replace(&mut w.endpoint, endpoint.clone());
    let served = serve(&w, &token, &main, "read");
    w.endpoint = real.clone();
    let address = served
        .url
        .trim_start_matches("http://")
        .trim_end_matches("/mcp")
        .to_owned();
    let bearer = fs::read_to_string(&token).unwrap();
    let (failed, invalid) = call(
        &served.url,
        bearer.trim(),
        "status",
        json!({"unexpected": true}),
    );
    assert!(failed && invalid.contains("Expected exactly"), "{invalid}");
    for tool in ["evidence", "decisions"] {
        let (failed, message) = call(&served.url, bearer.trim(), tool, json!({}));
        assert!(
            failed && message.contains("upgrade the workspace controller"),
            "{message}"
        );
    }
    let (failed, denied) = call(&served.url, bearer.trim(), "record_statement", json!({}));
    assert!(failed && denied.contains("Unknown tool"), "{denied}");
    let (_, malformed) = send("POST", &served.url, Some(bearer.trim()), "not json");
    assert_eq!(
        serde_json::from_str::<Value>(&malformed).unwrap()["error"]["code"],
        -32700
    );
    let row = report(&w, &address, &token, &main, Some("worker-b"));
    assert_eq!(row["level"], "attention");
    assert_eq!(
        report(&w, &address, &token, &main, Some("worker-b"))["level"],
        "attention"
    );
    let notes = crate::duty::posts_by(&w, "worker-a");
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0]["thread"], owner);
    assert!(
        notes[0]["body"]
            .as_str()
            .unwrap()
            .contains("Upgrade the workspace controller, restart the bridge")
    );
    drop(served);
    w.endpoint = endpoint.clone();
    let previous = launch(entry(&w, &address, &token, "worker-b", &main, "read"));
    let (failed, message) = call(&previous.url, bearer.trim(), "status", json!({}));
    assert!(
        failed && message.contains("upgrade the workspace controller"),
        "{message}"
    );
    let (failed, message) = call(
        &previous.url,
        bearer.trim(),
        "status",
        json!({"board":"full"}),
    );
    assert!(!failed && message.contains("known"), "{message}");
    drop(previous);
    w.endpoint = endpoint;
    let recovered = launch(entry(&w, &address, &token, "worker-b", &main, "read"));
    w.endpoint = real;
    let result = report(&w, &address, &token, &main, Some("worker-b"));
    assert_eq!(result["level"], "ok", "{result}");
    drop(recovered);
    let heads = server.join().unwrap();
    assert_eq!(heads.len(), 7);
    for (head, read) in heads.iter().zip([
        "summary",
        "evidence",
        "decisions",
        "summary",
        "",
        "summary",
        "summary",
    ]) {
        let head = head.as_str();
        let suffix = if read.is_empty() {
            String::new()
        } else {
            format!("&read={read}")
        };
        assert_eq!(
            head,
            format!("GET /agent-company/api/state?status={main}{suffix} HTTP/1.1 look")
        );
    }
    eprintln!("mixed startup exposes upgrade instruction and uses compact requests");
}
