use super::{State, bytes_url, types::*};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::collections::HashSet;

pub fn render(
    files: &State,
    source: &FileRef,
    content: &str,
    view: &str,
) -> super::super::Result<String> {
    let (_, body) = crate::frontmatter::parse::<serde_json::Value>(content)?;
    let events: Vec<_> = Parser::new_ext(
        body,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_HEADING_ATTRIBUTES,
    )
    .collect();
    let mut safe = vec![];
    let mut skip_image = false;
    for (i, event) in events.iter().cloned().enumerate() {
        if skip_image {
            if event == Event::End(TagEnd::Image) {
                skip_image = false;
            }
            continue;
        }
        let event = match event {
            Event::Html(html) | Event::InlineHtml(html) => Event::Text(html),
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let target = files
                    .relative(source, &dest_url)
                    .ok()
                    .filter(|e| e.kind == Kind::Image);
                if let Some(entry) = target {
                    Event::Start(Tag::Image {
                        link_type,
                        dest_url: bytes_url(view, &entry).into(),
                        title,
                        id,
                    })
                } else {
                    skip_image = true;
                    safe.push(Event::Text("[Image unavailable or not exposed]".into()));
                    continue;
                }
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let destination = if let Some(anchor) = dest_url.strip_prefix('#') {
                    format!("#file-{anchor}")
                } else if dest_url.starts_with("https://") || dest_url.starts_with("http://") {
                    dest_url.to_string()
                } else {
                    let (path, anchor) = dest_url.split_once('#').unwrap_or((&dest_url, ""));
                    match files.relative(source, path) {
                        Ok(entry) => format!(
                            "/agent-company/?file_root={}&file_path={}&file_anchor={}",
                            encode(&entry.reference.root),
                            encode(&entry.reference.path),
                            encode(anchor)
                        ),
                        Err(_) => "#file-unavailable".into(),
                    }
                };
                Event::Start(Tag::Link {
                    link_type,
                    dest_url: destination.into(),
                    title,
                    id,
                })
            }
            Event::Start(Tag::Heading {
                level,
                id,
                classes,
                attrs,
            }) => {
                let title = events[i + 1..]
                    .iter()
                    .take_while(|e| !matches!(e, Event::End(TagEnd::Heading(_))))
                    .filter_map(|e| match e {
                        Event::Text(t) | Event::Code(t) => Some(t.as_ref()),
                        _ => None,
                    })
                    .collect::<String>();
                let slug = id.map_or_else(
                    || {
                        title
                            .to_lowercase()
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join("-")
                    },
                    |id| id.to_string(),
                );
                Event::Start(Tag::Heading {
                    level,
                    id: Some(format!("file-{slug}").into()),
                    classes,
                    attrs,
                })
            }
            other => other,
        };
        safe.push(event);
    }
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, safe.into_iter());
    Ok(ammonia::Builder::default()
        .url_schemes(HashSet::from(["http", "https"]))
        .url_relative(ammonia::UrlRelative::PassThrough)
        .add_generic_attributes(&["id"])
        .link_rel(Some("noopener noreferrer"))
        .clean(&html)
        .to_string())
}
