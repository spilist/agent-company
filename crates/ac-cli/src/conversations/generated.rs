#[derive(Debug, PartialEq, Eq)]
pub enum Disposition {
    Insert,
    Replay,
    Conflict,
}

pub fn classify(present: bool, identical: bool) -> Disposition {
    match (present, identical) {
        (false, false) => Disposition::Insert,
        (false, true) => Disposition::Insert,
        (true, false) => Disposition::Conflict,
        (true, true) => Disposition::Replay,
    }
}

pub fn source_continues(previous: &[u8], incoming: &[u8]) -> bool {
    previous.len() <= incoming.len() && incoming.get(..previous.len()) == Some(previous)
}
