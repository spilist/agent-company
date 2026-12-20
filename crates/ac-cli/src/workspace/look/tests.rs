use super::scan_listening;

#[test]
fn readiness_discards_overlong_and_high_rate_prior_output() {
    let mut input = vec![b'x'; 1_048_576];
    input.push(b'\n');
    input.extend("noise\n".repeat(100_000).bytes());
    input.extend(b"Workspace listening on 127.0.0.1:1\n");
    input.extend(vec![b'z'; 1_048_576]);
    let mut ready = false;
    assert!(scan_listening(std::io::Cursor::new(input), || ready = true));
    assert!(ready);
}
