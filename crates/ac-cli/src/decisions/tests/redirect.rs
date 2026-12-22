use super::*;

#[test]
fn a_redirect_is_refused_and_the_request_goes_nowhere_else() {
    let (_home, home) = with_vault(A);
    let elsewhere = TcpListener::bind("127.0.0.1:0").unwrap();
    elsewhere.set_nonblocking(true).unwrap();
    let target = format!("http://{}/v1/decisions", elsewhere.local_addr().unwrap());
    let first = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1/decisions", first.local_addr().unwrap());
    let server = thread::spawn(move || {
        let (mut stream, _) = first.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut request = Vec::new();
        let mut chunk = [0; 4096];
        while let Ok(read @ 1..) = stream.read(&mut chunk) {
            request.extend_from_slice(&chunk[..read]);
            if request.windows(4).any(|window| window == b"\r\n\r\n") {
                break;
            }
        }
        let reply = format!(
            "HTTP/1.1 303 See Other\r\nLocation: {target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(reply.as_bytes()).unwrap();
    });
    let error = predicate_at(&home, &url, &json!({"x":1}), NEW, "p", "judge").unwrap_err();
    assert_error_safe(error.as_ref());
    server.join().unwrap();
    thread::sleep(Duration::from_millis(200));
    assert!(
        elsewhere.accept().is_err(),
        "the redirect target was contacted"
    );
}
