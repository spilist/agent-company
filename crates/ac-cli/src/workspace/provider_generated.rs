// Generated from journal/spec/Provider.lean.
pub fn provider_kind(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 || !bytes[0].is_ascii_lowercase() {
        return false;
    }
    let mut previous_dash = false;
    for &byte in &bytes[1..] {
        if byte.is_ascii_lowercase() || byte.is_ascii_digit() {
            previous_dash = false;
        } else if byte == b'-' && !previous_dash {
            previous_dash = true;
        } else {
            return false;
        }
    }
    !previous_dash
}
