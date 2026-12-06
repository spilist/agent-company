// Generated from journal/spec/Provider.lean.
const MAX_LENGTH: usize = 64;
#[rustfmt::skip]
const CATEGORY: [u8; 128] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
#[rustfmt::skip]
const TRANSITION: [[u8; 4]; 4] = [
    [3, 1, 3, 3],
    [3, 1, 1, 2],
    [3, 1, 1, 3],
    [3, 3, 3, 3],
];

#[rustfmt::skip]
pub fn provider_kind(value: &str) -> bool {
    if value.len() > MAX_LENGTH { return false; }
    let mut state = 0usize;
    for byte in value.bytes() {
        let category = CATEGORY.get(byte as usize).copied().unwrap_or(0);
        state = TRANSITION[state][category as usize] as usize;
    }
    state == 1
}
