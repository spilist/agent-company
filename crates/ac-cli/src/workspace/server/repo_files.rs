use super::{
    Actor, ApiResult, App, Arc, Extension, Json, Query, State, StatusCode, blocking, json,
};
use serde::Deserialize;

#[derive(Deserialize)]
// Other hosts still deserialize requests before returning the unsupported-host error.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(super) struct Request {
    repo: String,
    #[serde(default)]
    dir: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    q: String,
}

pub(super) async fn list(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
    Query(request): Query<Request>,
) -> ApiResult {
    serve(app, actor, request, false).await
}

pub(super) async fn read(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
    Query(request): Query<Request>,
) -> ApiResult {
    serve(app, actor, request, true).await
}

async fn serve(app: Arc<App>, actor: String, request: Request, read: bool) -> ApiResult {
    if !super::super::repositories::generated::file_access(actor == "commander", true, true) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({"error":"Only the commander can read repository files."})),
        ));
    }
    blocking(move || access(&app, &request, read)).await
}

#[cfg(target_os = "linux")]
fn access(app: &App, request: &Request, read: bool) -> super::Result<serde_json::Value> {
    use rustix::fs::{self, Dir, FileType, Mode, OFlags};
    use std::io::Read;
    let db = crate::storage::read_database(&app.root.join("journal.sqlite3"))?;
    let registered = super::super::repositories::exists(&db, &request.repo)?;
    let root = super::super::repositories::checkouts()
        .remove(&request.repo)
        .filter(|path| path.is_absolute());
    if !super::super::repositories::generated::file_access(true, registered, root.is_some()) {
        return Err("Repository is not registered or has no checkout on this host".into());
    }
    let root = root.ok_or("No checkout")?;
    let path = if read { &request.path } else { &request.dir };
    if path.starts_with('/')
        || (!path.is_empty()
            && path.split('/').any(|part| {
                !super::super::repositories::generated::file_component(
                    !part.is_empty(),
                    part.starts_with('.'),
                )
            }))
    {
        return Err("Invalid or hidden path".into());
    }
    if read && path.is_empty() {
        return Err("File path is empty".into());
    }
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    // Open every component of the configured checkout path without following links. Opening
    // the absolute path in one call would still follow a swapped ancestor symlink.
    let mut fd = fs::open("/", flags | OFlags::DIRECTORY, Mode::empty())?;
    for part in root.components() {
        match part {
            std::path::Component::RootDir => {}
            std::path::Component::Normal(name) => {
                fd = fs::openat(&fd, name, flags | OFlags::DIRECTORY, Mode::empty())?;
            }
            _ => return Err("Invalid checkout path".into()),
        }
    }
    let parts: Vec<_> = path.split('/').filter(|part| !part.is_empty()).collect();
    for (i, part) in parts.iter().enumerate() {
        let directory = !read || i + 1 < parts.len();
        fd = fs::openat(
            &fd,
            *part,
            flags
                | if directory {
                    OFlags::DIRECTORY
                } else {
                    OFlags::empty()
                },
            Mode::empty(),
        )?;
    }
    if read {
        let mut file = std::fs::File::from(fd);
        if !file.metadata()?.is_file() {
            return Err("Not a regular file".into());
        }
        let mut bytes = Vec::new();
        (&mut file).take(1024 * 1024 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > 1024 * 1024 {
            return Err("File exceeds preview limit".into());
        }
        let image = super::super::images::mime(&bytes);
        if let Some(mime) = image {
            return Ok(json!({"image":bytes,"mime":mime}));
        }
        let text = String::from_utf8(bytes)?;
        if path.to_ascii_lowercase().ends_with(".md")
            || path.to_ascii_lowercase().ends_with(".markdown")
        {
            let mut html = String::new();
            pulldown_cmark::html::push_html(
                &mut html,
                pulldown_cmark::Parser::new_ext(
                    &text,
                    pulldown_cmark::Options::ENABLE_TABLES
                        | pulldown_cmark::Options::ENABLE_STRIKETHROUGH,
                ),
            );
            let safe = ammonia::Builder::default()
                .rm_tags(&["img"])
                .url_relative(ammonia::UrlRelative::Deny)
                .url_schemes(std::collections::HashSet::from(["http", "https"]))
                .link_rel(Some("noopener noreferrer"))
                .clean(&html)
                .to_string();
            return Ok(json!({"text":text,"html":safe}));
        }
        return Ok(json!({"text":text}));
    }
    let mut entries = Vec::new();
    let mut pending = vec![(fd, path.to_owned())];
    let mut visited = 0;
    let mut truncated = false;
    while let Some((directory, base)) = pending.pop() {
        for entry in Dir::read_from(&directory)? {
            let entry = entry?;
            visited += 1;
            if visited > 20_000 || entries.len() >= 2000 {
                truncated = true;
                break;
            }
            let Ok(name) = entry.file_name().to_str() else {
                continue;
            };
            if !super::super::repositories::generated::file_component(
                !name.is_empty(),
                name.starts_with('.'),
            ) {
                continue;
            }
            let ty = entry.file_type();
            if ty != FileType::Directory && ty != FileType::RegularFile {
                continue;
            }
            let rel = if base.is_empty() {
                name.to_owned()
            } else {
                format!("{base}/{name}")
            };
            if !request.q.is_empty() && ty == FileType::Directory {
                if pending.len() >= 256 {
                    truncated = true;
                    continue;
                }
                if let Ok(child) =
                    fs::openat(&directory, name, flags | OFlags::DIRECTORY, Mode::empty())
                {
                    pending.push((child, rel.clone()));
                }
            }
            if request.q.is_empty() || rel.to_lowercase().contains(&request.q.to_lowercase()) {
                entries.push(json!({"name":name,"rel":rel,"path":rel,"is_dir":ty == FileType::Directory,"previewable":ty == FileType::RegularFile}));
            }
        }
        if visited > 20_000 || entries.len() >= 2000 {
            truncated = true;
            break;
        }
    }
    entries.sort_by_key(|e| {
        (
            !e["is_dir"].as_bool().unwrap_or(false),
            e["name"].as_str().unwrap_or_default().to_lowercase(),
        )
    });
    Ok(json!({"dir":path,"entries":entries,"truncated":truncated}))
}

#[cfg(not(target_os = "linux"))]
fn access(_: &App, _: &Request, _: bool) -> super::Result<serde_json::Value> {
    Err("Repository file access requires descriptor-relative Linux APIs".into())
}
