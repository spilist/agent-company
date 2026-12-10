use super::generated;

/// One unread message as its receiver is owed it: its latest text, and for a correction the
/// amendment the receiver held and when the author amended it.
pub(super) struct Unread {
    pub id: String,
    pub digest: String,
    pub actor: String,
    pub at: String,
    pub engine: String,
    pub source: String,
    pub body: String,
    pub sequence: i64,
    pub version: u64,
    pub corrects: Option<u64>,
    pub corrected: Option<String>,
    pub linked_correction: bool,
}

impl Unread {
    pub fn read(r: &rusqlite::Row) -> rusqlite::Result<Self> {
        let held = r
            .get::<_, Option<i64>>(8)?
            .and_then(|n| u64::try_from(n).ok());
        let latest: Option<String> = r.get(9)?;
        // A latest amendment that cannot be read fails the claim; the original is not typed in its place.
        let latest: Option<(u64, String, String, String)> = latest
            .map(|json| serde_json::from_str(&json))
            .transpose()
            .map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(9, rusqlite::types::Type::Text, e.into())
            })?;
        let version = latest.as_ref().map_or(0, |amended| amended.0);
        let correction = generated::correction(held, version);
        let (body, digest, amended) = match latest {
            Some((_, body, digest, at)) => (body, digest, Some(at)),
            None => (r.get(6)?, r.get(1)?, None),
        };
        Ok(Self {
            id: r.get(0)?,
            digest,
            actor: r.get(2)?,
            at: r.get(3)?,
            engine: r.get(4)?,
            source: r.get(5)?,
            body,
            sequence: r.get(7)?,
            version,
            corrects: held.filter(|_| correction),
            corrected: amended.filter(|_| correction),
            linked_correction: r.get(10)?,
        })
    }
}
