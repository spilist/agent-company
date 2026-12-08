use std::io::{self, Read};

#[derive(Default)]
pub struct InterruptedOnce(bool);

impl Read for InterruptedOnce {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if !self.0 {
            self.0 = true;
            return Err(io::ErrorKind::Interrupted.into());
        }
        out[0] = 7;
        Ok(1)
    }
}
