use super::{Bytes, Value, pack::Packer};
use std::io::{BufWriter, Read};

#[derive(Debug)]
pub(in crate::workspace::server) struct Ready {
    pub stamp: String,
    pub tag: String,
    pub body: String,
    pub gzip: Bytes,
}

fn finish(packer: BufWriter<Packer>) -> std::io::Result<Bytes> {
    let packer = packer.into_inner().map_err(|e| e.into_error())?;
    Ok(packer.finish()?.into())
}

impl Ready {
    pub fn new(tag: String, value: &Value) -> crate::workspace::Result<Self> {
        let mut packer = BufWriter::new(Packer::default());
        serde_json::to_writer(&mut packer, value)?;
        let gzip = finish(packer)?;
        Ok(Self {
            stamp: tag.clone(),
            tag,
            body: crate::storage::digest(&gzip),
            gzip,
        })
    }

    pub fn by_content(
        stamp: String,
        reader: &str,
        mut view: Value,
    ) -> crate::workspace::Result<Self> {
        settle(&mut view);
        let ready = Self::new(stamp, &view)?;
        let tag = crate::storage::digest(format!("{reader}{}", ready.body).as_bytes());
        Ok(Self {
            tag: format!("\"{tag}\""),
            ..ready
        })
    }

    pub(super) fn raw_bytes(&self) -> u64 {
        let size = self.gzip.last_chunk().copied().map(u32::from_le_bytes);
        size.unwrap_or_default().into()
    }

    pub(super) fn raw(&self) -> std::io::Result<Vec<u8>> {
        let mut raw = Vec::with_capacity(self.gzip.len() * 4);
        flate2::read::GzDecoder::new(&self.gzip[..]).read_to_end(&mut raw)?;
        Ok(raw)
    }
}

fn settle(view: &mut Value) {
    for row in rows(view, &["conditions"]) {
        let fresh = row["stale"] == false;
        drop_field(Some(row), "report_sequence");
        if fresh {
            drop_field(Some(row), "observed_at");
        }
    }
    for goal in rows(view, &["home", "goals"]) {
        drop_field(goal.get_mut("check"), "age_seconds");
    }
    for goal in rows(view, &["idle_offer", "goals"]) {
        drop_field(Some(goal), "idle_seconds");
    }
    drop_field(view.get_mut("idle_offer"), "observed_at");
    drop_field(view.get_mut("journal"), "observed_at");
}

fn rows<'a>(view: &'a mut Value, path: &[&str]) -> impl Iterator<Item = &'a mut Value> {
    path.iter()
        .try_fold(view, |value, name| value.get_mut(name))
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
}

fn drop_field(row: Option<&mut Value>, name: &str) {
    if let Some(row) = row.and_then(Value::as_object_mut) {
        row.remove(name);
    }
}

#[cfg(test)]
#[path = "content_tests.rs"]
mod tests;
