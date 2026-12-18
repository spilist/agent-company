use std::{
    io::{Read, Write},
    net::TcpStream,
    time::Duration,
};

/// Send a request up to its body, which it offers and holds back until the entry asks for it.
pub fn open(url: &str, length: usize, head: &[u8]) -> TcpStream {
    let address = url.trim_start_matches("http://").trim_end_matches("/mcp");
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let line = format!(
        "POST /mcp HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nExpect: 100-continue\r\nContent-Type: application/json\r\nContent-Length: {length}\r\n"
    );
    stream
        .write_all(&[line.as_bytes(), head, b"\r\n"].concat())
        .unwrap();
    stream
}

/// The next response head: `100 Continue` once the entry waits for the body, or its refusal.
pub fn head(stream: &mut TcpStream) -> String {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0u8];
        stream.read_exact(&mut byte).unwrap();
        head.push(byte[0]);
    }
    String::from_utf8(head).unwrap()
}

/// The status and whether the response carried a body.
pub fn answer(mut stream: TcpStream) -> (u16, bool) {
    let status = head(&mut stream)
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let mut text = Vec::new();
    stream.read_to_end(&mut text).unwrap();
    (status, !text.is_empty())
}

/// A request the entry has admitted and whose body it is waiting for.
pub fn paused(url: &str, lines: &[u8], body: &str) -> TcpStream {
    let mut stream = open(url, body.len(), lines);
    assert_eq!(head(&mut stream), "HTTP/1.1 100 Continue\r\n\r\n");
    stream
}

pub fn finish(mut stream: TcpStream, body: &str) -> (u16, bool) {
    stream.write_all(body.as_bytes()).unwrap();
    answer(stream)
}

/// A request refused on its header lines alone, which may repeat a name or hold any byte.
pub fn refused_head(url: &str, lines: &[u8], body: &str) -> (u16, bool) {
    answer(open(url, body.len(), lines))
}

pub fn bearer(token: &str) -> Vec<u8> {
    format!("Authorization: Bearer {token}\r\n").into_bytes()
}
