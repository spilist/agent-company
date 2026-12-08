mod api;
mod generated;
mod markdown;
mod native;
mod sessions;
mod stream;
mod types;

pub use api::router;
pub use generated::RULES;
use generated::{Access, ExpectedVersion, Request};
use serde::Serialize;
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Component, Path, PathBuf},
    sync::Mutex,
};
use types::*;

struct Exposure {
    id: String,
    label: String,
    path: PathBuf,
    anchor: File,
    basename: Option<String>,
}
pub struct State {
    store: PathBuf,
    origin: String,
    host: String,
    epoch: String,
    roots: Vec<Exposure>,
    sessions: Mutex<sessions::Sessions>,
    cursors: Mutex<HashMap<String, Cursor>>,
}
struct Cursor {
    actor: String,
    reference: FileRef,
    version: String,
    directory: native::Directory,
    touched: u64,
}
pub struct Opened {
    file: File,
    entry: Entry,
}

#[derive(Serialize)]
struct RootView<'a> {
    id: &'a str,
    label: &'a str,
    path: &'a Path,
    kind: &'static str,
}
#[derive(Serialize)]
struct Listing {
    entry: Entry,
    entries: Vec<Entry>,
    next: Option<String>,
    scanned: usize,
    skipped: usize,
}
#[derive(Serialize)]
struct TextView {
    entry: Entry,
    source: String,
    html: Option<String>,
    digest: String,
    notice: Option<String>,
}

fn access(supported: bool) -> Access {
    Access {
        authenticated: true,
        exposed_root: true,
        allowed_path: true,
        confined_handle: true,
        supported_entry: supported,
    }
}

impl State {
    pub fn load(store: &Path, origin: &str, config: Option<&Path>) -> super::Result<Self> {
        let config: Config = match config {
            Some(path) => serde_json::from_slice(&std::fs::read(path)?)?,
            None => Config {
                host: "Local host".into(),
                roots: vec![],
            },
        };
        if config.host.trim().is_empty() || config.roots.len() > 64 {
            return Err("File exposure configuration requires a host and at most 64 roots".into());
        }
        let mut roots: Vec<Exposure> = vec![];
        for r in config.roots {
            if r.id.is_empty()
                || r.id.len() > 64
                || !r
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                || r.label.trim().is_empty()
                || !r.path.is_absolute()
            {
                return Err(
                    "File exposures need a unique simple ID, label and absolute path".into(),
                );
            }
            let m = std::fs::symlink_metadata(&r.path)?;
            if !m.is_dir() && !m.is_file() {
                return Err(
                    "File exposures must be ordinary directories or files, not symlinks".into(),
                );
            }
            let path = r.path.canonicalize()?;
            if roots.iter().any(|other| {
                other.id == r.id || path.starts_with(&other.path) || other.path.starts_with(&path)
            }) {
                return Err("File exposures must not duplicate or overlap".into());
            }
            let (anchor, basename) = if m.is_dir() {
                (native::anchor(&path)?, None)
            } else {
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .ok_or("Exposure filename must be UTF-8")?
                    .to_owned();
                if !native::valid_path(&name) {
                    return Err("Hidden or unsupported exposure filename".into());
                }
                (
                    native::anchor(path.parent().ok_or("Exposure needs a parent")?)?,
                    Some(name),
                )
            };
            roots.push(Exposure {
                id: r.id,
                label: r.label,
                path,
                anchor,
                basename,
            });
        }
        Ok(Self {
            store: store.into(),
            origin: origin.into(),
            host: config.host,
            epoch: random()?,
            roots,
            sessions: Mutex::default(),
            cursors: Mutex::default(),
        })
    }
    fn root(&self, reference: &FileRef) -> Result<&Exposure> {
        self.roots
            .iter()
            .find(|r| r.id == reference.root)
            .ok_or_else(Error::denied)
    }
    fn open(&self, reference: &FileRef) -> Result<Opened> {
        let root = self.root(reference)?;
        if !native::valid_path(&reference.path)
            || (root.basename.is_some() && !reference.path.is_empty())
        {
            return Err(Error::denied());
        }
        let file = native::open(
            &root.anchor,
            root.basename.as_deref().unwrap_or(&reference.path),
        )?;
        let metadata = file.metadata().map_err(Error::io)?;
        if root.basename.is_some() && !metadata.is_file() {
            return Err(Error::unsupported());
        }
        let absolute = self.absolute(reference)?;
        let kind = kind(&absolute, &metadata);
        let version = self.version(reference, &metadata);
        let mime = match kind {
            Kind::Text => "text/plain; charset=utf-8".into(),
            Kind::Markdown => "text/markdown; charset=utf-8".into(),
            Kind::Download | Kind::Unsupported => "application/octet-stream".into(),
            _ => mime_guess::from_path(&absolute)
                .first_or_octet_stream()
                .to_string(),
        };
        let name = absolute
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&root.label)
            .to_owned();
        Ok(Opened {
            file,
            entry: Entry {
                reference: reference.clone(),
                name,
                kind,
                mime,
                size: metadata.len(),
                version,
                observed_at: now(),
            },
        })
    }
    fn version(&self, reference: &FileRef, metadata: &std::fs::Metadata) -> String {
        crate::storage::digest(
            format!(
                "{}:{}:{}:{}",
                self.epoch,
                reference.root,
                reference.path,
                native::stamp(metadata)
            )
            .as_bytes(),
        )
    }
    fn observe_entry(&self, reference: &FileRef) -> Result<Entry> {
        let opened = self.open(reference)?;
        if !generated::permitted(
            access(opened.entry.kind != Kind::Unsupported),
            generated::observe(true, true, true),
            Request::Metadata,
        ) {
            return Err(Error::unsupported());
        }
        Ok(opened.entry)
    }
    fn absolute(&self, reference: &FileRef) -> Result<PathBuf> {
        let root = self.root(reference)?;
        Ok(if root.basename.is_some() {
            root.path.clone()
        } else {
            root.path.join(&reference.path)
        })
    }
    fn resolve(&self, reference: &str) -> Result<Entry> {
        let path = Path::new(reference);
        if !path.is_absolute() {
            return Err(Error::denied());
        }
        for root in &self.roots {
            let relative = if root.basename.is_some() {
                if path != root.path {
                    continue;
                }
                "".to_owned()
            } else {
                let Ok(relative) = path.strip_prefix(&root.path) else {
                    continue;
                };
                relative.to_str().ok_or_else(Error::denied)?.to_owned()
            };
            return self.observe_entry(&FileRef {
                root: root.id.clone(),
                path: relative,
            });
        }
        Err(Error::denied())
    }
    fn content(&self, reference: &FileRef, version: Option<&str>) -> Result<Opened> {
        let expected = match version {
            None | Some("") => ExpectedVersion::Absent,
            Some(v) if v.len() != 64 || !v.bytes().all(|b| b.is_ascii_hexdigit()) => {
                ExpectedVersion::Invalid
            }
            Some(_) => ExpectedVersion::Matching,
        };
        if !generated::bytes_readable(
            access(true),
            generated::observe(true, true, true),
            Request::Content(expected),
        ) {
            return Err(Error::new(
                axum::http::StatusCode::BAD_REQUEST,
                "version_required",
                "Content reads require a valid observation version. Observe this entry first.",
            ));
        }
        let opened = self.open(reference)?;
        let expected = if version == Some(opened.entry.version.as_str()) {
            ExpectedVersion::Matching
        } else {
            ExpectedVersion::Different
        };
        let observation = generated::observe(true, true, true);
        let regular = !matches!(opened.entry.kind, Kind::Directory | Kind::Unsupported);
        if !generated::bytes_readable(access(regular), observation, Request::Content(expected)) {
            return Err(if !regular {
                Error::unsupported()
            } else {
                Error::changed()
            });
        }
        Ok(opened)
    }
    fn list(
        &self,
        actor: &str,
        reference: &FileRef,
        continuation: Option<&str>,
    ) -> Result<Listing> {
        let mut cursors = self.cursors.lock().map_err(|_| Error::unavailable())?;
        let time = now();
        cursors.retain(|_, c| c.touched + 300_000 > time);
        let opened = self.open(reference)?;
        if opened.entry.kind != Kind::Directory {
            return Err(Error::unsupported());
        }
        let mut cursor = if let Some(id) = continuation {
            if cursors
                .get(id)
                .is_some_and(|c| c.actor != actor || c.reference != *reference)
            {
                return Err(Error::denied());
            }
            let cursor = cursors.remove(id).ok_or_else(|| {
                Error::new(
                    axum::http::StatusCode::CONFLICT,
                    "listing_expired",
                    "This listing expired or was already advanced. Restart the directory listing.",
                )
            })?;
            if cursor.actor != actor
                || cursor.reference != *reference
                || cursor.version != opened.entry.version
            {
                return Err(Error::changed());
            }
            cursor
        } else {
            Cursor {
                actor: actor.into(),
                reference: reference.clone(),
                version: opened.entry.version.clone(),
                directory: native::Directory::new(&opened.file)?,
                touched: time,
            }
        };
        drop(cursors);
        let mut entries = vec![];
        let mut scanned = 0;
        let mut skipped = 0;
        let mut ended = false;
        while entries.len() < 200 && scanned < 1000 {
            let Some(name) = cursor.directory.next()? else {
                ended = true;
                break;
            };
            scanned += 1;
            let Some(name) = name.filter(|s| native::valid_path(s) && !s.is_empty()) else {
                skipped += 1;
                continue;
            };
            let path = if reference.path.is_empty() {
                name
            } else {
                format!("{}/{}", reference.path, name)
            };
            match self.open(&FileRef {
                root: reference.root.clone(),
                path,
            }) {
                Ok(entry) => entries.push(entry.entry),
                Err(_) => skipped += 1,
            }
        }
        if self
            .open(reference)
            .map(|o| o.entry.version)
            .ok()
            .as_deref()
            != Some(cursor.version.as_str())
        {
            return Err(Error::changed());
        }
        let next = if ended {
            None
        } else {
            let mut cursors = self.cursors.lock().map_err(|_| Error::unavailable())?;
            while cursors.len() >= 128 || cursors.values().filter(|c| c.actor == actor).count() >= 8
            {
                let per_actor = cursors.values().filter(|c| c.actor == actor).count() >= 8;
                let oldest = cursors
                    .iter()
                    .filter(|(_, c)| !per_actor || c.actor == actor)
                    .min_by_key(|(_, c)| c.touched)
                    .map(|(id, _)| id.clone());
                if let Some(id) = oldest {
                    cursors.remove(&id);
                } else {
                    break;
                }
            }
            let id = random()?;
            cursor.touched = time;
            cursors.insert(id.clone(), cursor);
            Some(id)
        };
        Ok(Listing {
            entry: opened.entry,
            entries,
            next,
            scanned,
            skipped,
        })
    }
    fn text(&self, reference: &FileRef, version: Option<&str>, view: &str) -> Result<TextView> {
        let opened = self.content(reference, version)?;
        if !matches!(opened.entry.kind, Kind::Text | Kind::Markdown) {
            return Err(Error::unsupported());
        }
        if opened.entry.size > 1024 * 1024 {
            return Err(Error::new(
                axum::http::StatusCode::PAYLOAD_TOO_LARGE,
                "large_text",
                "This text is larger than 1 MiB. Download its bytes instead.",
            ));
        }
        let mut bytes = vec![];
        native::data(&opened.file)?
            .take(1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(Error::io)?;
        if bytes.len() > 1024 * 1024
            || self.version(reference, &opened.file.metadata().map_err(Error::io)?)
                != opened.entry.version
        {
            return Err(Error::changed());
        }
        let digest = crate::storage::digest(&bytes);
        let source = String::from_utf8(bytes).map_err(|_| {
            Error::new(
                axum::http::StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "encoding",
                "This file is not UTF-8 text. Download its bytes instead.",
            )
        })?;
        let (html, notice) = if opened.entry.kind == Kind::Markdown {
            match markdown::render(self, reference, &source, view) {
                Ok(html) => (Some(html), None),
                Err(_) => (
                    None,
                    Some(
                        "Markdown frontmatter could not be parsed. Showing the original source."
                            .into(),
                    ),
                ),
            }
        } else {
            (None, None)
        };
        Ok(TextView {
            entry: opened.entry,
            source,
            html,
            digest,
            notice,
        })
    }
    fn relative(&self, source: &FileRef, destination: &str) -> Result<Entry> {
        let source = self.absolute(source)?;
        let mut path = source.parent().ok_or_else(Error::denied)?.to_path_buf();
        if destination.starts_with('/') || destination.contains(['\\', '\0', ':']) {
            return Err(Error::denied());
        }
        let decoded = percent_encoding::percent_decode_str(destination)
            .decode_utf8()
            .map_err(|_| Error::denied())?;
        for component in Path::new(decoded.as_ref()).components() {
            match component {
                Component::Normal(p) => path.push(p),
                Component::CurDir => {}
                Component::ParentDir => {
                    if !path.pop() {
                        return Err(Error::denied());
                    }
                }
                _ => return Err(Error::denied()),
            }
        }
        self.resolve(path.to_str().ok_or_else(Error::denied)?)
    }
}

fn kind(path: &Path, metadata: &std::fs::Metadata) -> Kind {
    if metadata.is_dir() {
        return Kind::Directory;
    }
    if !metadata.is_file() {
        return Kind::Unsupported;
    }
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "md" | "markdown" => Kind::Markdown,
        "txt" | "rs" | "ts" | "js" | "mjs" | "json" | "toml" | "yaml" | "yml" | "svelte"
        | "css" | "lean" | "sh" | "sql" | "log" | "lock" | "csv" | "xml" | "py" | "c" | "h" => {
            Kind::Text
        }
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "bmp" => Kind::Image,
        "pdf" => Kind::Pdf,
        "wav" | "mp3" | "ogg" | "flac" | "m4a" => Kind::Audio,
        "mp4" | "webm" | "ogv" => Kind::Video,
        _ => Kind::Download,
    }
}

fn bytes_url(view: &str, entry: &Entry) -> String {
    format!(
        "/agent-company/api/files/view/{view}/{}?path={}&version={}",
        encode(&entry.reference.root),
        encode(&entry.reference.path),
        entry.version
    )
}

#[cfg(test)]
mod model_tests;

#[cfg(test)]
mod tests;
