//! Bound source pages without dropping large, intact messages or their attachments.
use super::Result;
use serde::Serialize;

const LIMIT: usize = 8 * 1024 * 1024;

pub(super) fn end<T: Serialize>(events: &[T], offset: usize) -> Result<usize> {
    let mut size = 2usize; // JSON array brackets.
    let mut end = offset;
    while end < events.len() && end - offset < 50 {
        let bytes = serde_json::to_vec(&events[end])?.len();
        let next = size
            .saturating_add(bytes)
            .saturating_add(usize::from(end > offset));
        if next > LIMIT {
            if end == offset {
                return Err(
                    "A source input exceeds the retrieval limit; context remains unread".into(),
                );
            }
            break;
        }
        size = next;
        end += 1;
    }
    Ok(end)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pages_large_inputs_without_silent_truncation() {
        let events = vec!["a".repeat(5 * 1024 * 1024), "b".repeat(5 * 1024 * 1024)];
        assert_eq!(end(&events, 0).unwrap(), 1);
        assert_eq!(end(&events, 1).unwrap(), 2);
        assert!(end(&["x".repeat(LIMIT)], 0).is_err());
    }
}
