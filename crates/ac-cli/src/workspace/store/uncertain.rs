use std::fmt;

#[derive(Debug)]
pub struct ReceiptUncertain(pub(crate) String);
impl fmt::Display for ReceiptUncertain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
impl std::error::Error for ReceiptUncertain {}
