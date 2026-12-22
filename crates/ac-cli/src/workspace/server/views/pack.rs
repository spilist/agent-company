use flate2::{Compression, write::GzEncoder};
use std::io::{Result, Write};

const LARGE: usize = 8 << 20;
const FAST: Compression = Compression::new(2);

#[derive(Default)]
pub(super) struct Packer {
    start: Vec<u8>,
    encoder: Option<GzEncoder<Vec<u8>>>,
}

impl Packer {
    pub fn finish(self) -> Result<Vec<u8>> {
        if let Some(encoder) = self.encoder {
            return encoder.finish();
        }
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&self.start)?;
        encoder.finish()
    }

    pub fn mark(&mut self) -> Result<&[u8]> {
        if self.encoder.is_none() {
            let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(&std::mem::take(&mut self.start))?;
            self.encoder = Some(encoder);
        }
        let Some(encoder) = &mut self.encoder else {
            return Ok(&[]);
        };
        encoder.flush()?;
        Ok(encoder.get_ref())
    }
}

impl Write for Packer {
    fn write(&mut self, part: &[u8]) -> Result<usize> {
        if self.encoder.is_none() {
            self.start.extend_from_slice(part);
            if self.start.len() <= LARGE {
                return Ok(part.len());
            }
            let encoder = GzEncoder::new(Vec::new(), FAST);
            let start = std::mem::take(&mut self.start);
            self.encoder.insert(encoder).write_all(&start)?;
            return Ok(part.len());
        }
        self.encoder.as_mut().map_or(Ok(0), |e| e.write(part))
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

#[test]
fn only_a_large_body_is_packed_at_the_fast_level() {
    use std::io::Read;
    for (size, expected) in [
        (LARGE, Compression::default()),
        (LARGE + 1, FAST),
        (LARGE * 3, FAST),
    ] {
        let body: Vec<u8> = (0..size).map(|n| (n * n / 7) as u8).collect();
        let mut packer = Packer::default();
        for part in body.chunks(1 << 16) {
            packer.write_all(part).unwrap();
        }
        let packed = packer.finish().unwrap();
        let mut whole = GzEncoder::new(Vec::new(), expected);
        whole.write_all(&body).unwrap();
        assert!(packed == whole.finish().unwrap(), "{size} bytes");
        let mut raw = Vec::new();
        flate2::read::GzDecoder::new(&packed[..])
            .read_to_end(&mut raw)
            .unwrap();
        assert!(raw == body, "{size} bytes");
    }
}
