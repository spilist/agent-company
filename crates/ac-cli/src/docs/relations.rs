use super::{Violation, generated, select};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Endpoint {
    pub path: PathBuf,
    pub fragment: Option<String>,
    pub revision: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RelationEdge {
    pub source: Endpoint,
    pub target: Endpoint,
    pub kind: String,
    pub scope: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Origin {
    pub path: PathBuf,
    pub surface: &'static str,
    pub line: usize,
    pub byte_start: usize,
    pub byte_end: usize,
    pub pointer: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Declaration {
    pub id: usize,
    pub edge: RelationEdge,
    pub origin: Origin,
}

#[derive(Debug, Serialize)]
pub struct Inference {
    pub edge: RelationEdge,
    pub via: Vec<usize>,
    pub inverse: bool,
}

#[derive(Debug, Serialize)]
pub struct Error {
    pub origin: Origin,
    #[serde(flatten)]
    pub violation: Violation,
    pub via: Vec<usize>,
}

#[derive(Debug, Default, Serialize)]
pub struct Graph {
    pub declarations: Vec<Declaration>,
    pub derived: Vec<Inference>,
    pub errors: Vec<Error>,
}

struct Attributes {
    values: Map<String, Value>,
    consumed: usize,
}

impl Graph {
    fn reject(&mut self, origin: &Origin, rule: &str, message: &str, via: Vec<usize>) {
        self.errors.push(Error {
            origin: origin.clone(),
            violation: Violation::new(rule, message),
            via,
        });
    }

    fn declare(&mut self, origin: Origin, value: &Value, destination: &str) {
        match endpoint(&origin.path, destination, value["revision"].as_str()) {
            Ok(target) => self.declarations.push(Declaration {
                id: self.declarations.len(),
                edge: RelationEdge {
                    source: Endpoint {
                        path: origin.path.clone(),
                        fragment: None,
                        revision: None,
                    },
                    target,
                    kind: value["kind"].as_str().unwrap().into(),
                    scope: value["scope"].as_str().unwrap().into(),
                },
                origin,
            }),
            Err(message) => self.reject(&origin, "relation.endpoint", &message, vec![]),
        }
    }

    fn document(&mut self, path: PathBuf, markdown: &str) {
        let mut origin = Origin {
            path,
            surface: "frontmatter",
            line: 1,
            byte_start: 0,
            byte_end: markdown.len(),
            pointer: None,
        };
        let (metadata, body) = match crate::frontmatter::parse::<Value>(markdown) {
            Ok(value) => value,
            Err(message) => {
                self.reject(&origin, "document.frontmatter", &message, vec![]);
                return;
            }
        };
        let offset = markdown.len() - body.len();
        origin.byte_end = offset;
        let errors = generated::check_metadata(metadata.as_ref());
        if !errors.is_empty() {
            for violation in errors {
                self.errors.push(Error {
                    origin: origin.clone(),
                    violation,
                    via: vec![],
                });
            }
            return;
        }
        if let Some(items) = metadata
            .as_ref()
            .and_then(|value| value["relations"].as_array())
        {
            for (index, item) in items.iter().enumerate() {
                origin.pointer = Some(format!("/relations/{index}"));
                match markdown_target(item["target"].as_str().unwrap()) {
                    Ok(destination) => self.declare(origin.clone(), item, &destination),
                    Err(message) => self.reject(&origin, "relation.target", &message, vec![]),
                }
            }
        }
        let mut image_depth = 0;
        for (event, range) in Parser::new(body).into_offset_iter() {
            match &event {
                Event::Start(Tag::Image { .. }) => image_depth += 1,
                Event::End(TagEnd::Image) => image_depth -= 1,
                _ => {}
            }
            if image_depth != 0 {
                continue;
            }
            let Event::Start(Tag::Link { dest_url, .. }) = event else {
                continue;
            };
            let Some(attributes) = relation_attributes(&body[range.end..]) else {
                continue;
            };
            let start = offset + range.start;
            let mut origin = Origin {
                path: origin.path.clone(),
                surface: "link",
                line: markdown[..start].bytes().filter(|b| *b == b'\n').count() + 1,
                byte_start: start,
                byte_end: offset + range.end,
                pointer: None,
            };
            let mut attributes = match attributes {
                Ok(parsed) => {
                    origin.byte_end += parsed.consumed;
                    parsed.values
                }
                Err(message) => {
                    self.reject(&origin, "relation.attributes", &message, vec![]);
                    continue;
                }
            };
            if attributes.contains_key("kind") || attributes.contains_key("target") {
                self.reject(
                    &origin,
                    "relation.attributes",
                    "Use rel for the kind; the link supplies its target.",
                    vec![],
                );
                continue;
            }
            let kind = attributes.remove("rel").unwrap();
            attributes.insert("kind".into(), kind);
            attributes.insert("target".into(), Value::String(dest_url.to_string()));
            let value = Value::Object(attributes);
            let errors = generated::check_relation(&value);
            if errors.is_empty() {
                self.declare(origin, &value, &dest_url);
            } else {
                for violation in errors {
                    self.errors.push(Error {
                        origin: origin.clone(),
                        violation,
                        via: vec![],
                    });
                }
            }
        }
    }
}

pub fn build(paths: &[PathBuf]) -> io::Result<Graph> {
    let mut graph = Graph::default();
    for path in select(paths, false)? {
        graph.document(path.clone(), &fs::read_to_string(path)?);
    }
    let mut seen = BTreeMap::new();
    for declaration in &graph.declarations {
        if let Some(previous) = seen.insert(&declaration.edge, declaration.id) {
            graph.errors.push(Error {
                origin: declaration.origin.clone(),
                violation: Violation::new(
                    "relation.duplicate",
                    "Declare a fact once; use the derived graph for other views.",
                ),
                via: vec![previous, declaration.id],
            });
        }
    }
    if !graph.errors.is_empty() {
        return Ok(graph);
    }
    let base: Vec<_> = graph
        .declarations
        .iter()
        .map(|declaration| declaration.edge.clone())
        .collect();
    let known = closure(&base);
    for (edge, via) in &known {
        if edge.source == edge.target && generated::acyclic(&edge.kind) {
            let origin = graph.declarations[via[0]].origin.clone();
            graph.reject(
                &origin,
                "relation.cycle",
                &format!("{} has a cycle in scope {:?}.", edge.kind, edge.scope),
                via.clone(),
            );
        }
    }
    if graph.errors.is_empty() {
        graph.derived = inferred(&known)
            .into_iter()
            .filter(|item| item.inverse || !base.contains(&item.edge))
            .collect();
    }
    Ok(graph)
}

fn closure(base: &[RelationEdge]) -> BTreeMap<RelationEdge, Vec<usize>> {
    let mut known: BTreeMap<_, _> = base
        .iter()
        .enumerate()
        .map(|(i, edge)| (edge.clone(), vec![i]))
        .collect();
    for _ in 0..base.len() {
        for (left, via) in known.clone() {
            for (index, right) in base.iter().enumerate() {
                if left.target == right.source
                    && left.kind == right.kind
                    && left.scope == right.scope
                    && generated::transitive(&left.kind)
                {
                    let edge = RelationEdge {
                        target: right.target.clone(),
                        ..left.clone()
                    };
                    known.entry(edge).or_insert_with(|| {
                        let mut chain = via.clone();
                        chain.push(index);
                        chain
                    });
                }
            }
        }
    }
    known
}

fn inferred(known: &BTreeMap<RelationEdge, Vec<usize>>) -> Vec<Inference> {
    let mut output = Vec::new();
    for (edge, via) in known {
        output.push(Inference {
            edge: edge.clone(),
            via: via.clone(),
            inverse: false,
        });
        if let Some(kind) = generated::policy(&edge.kind) {
            output.push(Inference {
                edge: RelationEdge {
                    source: edge.target.clone(),
                    target: edge.source.clone(),
                    kind: generated::kind_inverse(kind),
                    scope: edge.scope.clone(),
                },
                via: via.clone(),
                inverse: true,
            });
        }
    }
    output
}

fn markdown_target(text: &str) -> Result<String, String> {
    let text = text.trim();
    let links: Vec<_> = Parser::new(text)
        .into_offset_iter()
        .filter_map(|(event, range)| {
            if let Event::Start(Tag::Link { dest_url, .. }) = event {
                Some((dest_url.to_string(), range))
            } else {
                None
            }
        })
        .collect();
    match links.as_slice() {
        [(destination, range)] if range.start == 0 && range.end == text.len() => {
            Ok(destination.clone())
        }
        _ => {
            Err("Use exactly one Markdown link, for example [Decision](<Decision Name.md>).".into())
        }
    }
}

fn endpoint(source: &Path, destination: &str, revision: Option<&str>) -> Result<Endpoint, String> {
    if destination.contains(':') || destination.starts_with('/') {
        return Err("Typed relations require a relative local Markdown target; use ordinary links for external sources.".into());
    }
    let (path, fragment) = destination
        .split_once('#')
        .map_or((destination, None), |(path, fragment)| {
            (path, Some(fragment))
        });
    let decoded = percent_decode(path)?;
    let target = if decoded.is_empty() {
        source.to_owned()
    } else {
        source.parent().unwrap().join(decoded)
    };
    let target = target
        .canonicalize()
        .map_err(|error| format!("Cannot resolve relation target {destination:?}: {error}"))?;
    if !target.is_file() || target.extension().is_none_or(|extension| extension != "md") {
        return Err("A typed relation target must be a Markdown file.".into());
    }
    Ok(Endpoint {
        path: target,
        fragment: fragment
            .filter(|text| !text.is_empty())
            .map(percent_decode)
            .transpose()?,
        revision: revision.map(str::to_owned),
    })
}

fn percent_decode(text: &str) -> Result<String, String> {
    let mut bytes = text.as_bytes().iter().copied();
    let mut decoded = Vec::new();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let high = bytes.next().and_then(|value| (value as char).to_digit(16));
            let low = bytes.next().and_then(|value| (value as char).to_digit(16));
            let (Some(high), Some(low)) = (high, low) else {
                return Err("Invalid percent escape in relation target.".into());
            };
            decoded.push((high * 16 + low) as u8);
        } else {
            decoded.push(byte);
        }
    }
    String::from_utf8(decoded).map_err(|_| "Relation targets must decode to UTF-8.".into())
}

fn relation_attributes(rest: &str) -> Option<Result<Attributes, String>> {
    if !rest.starts_with('{') {
        return None;
    }
    let line = rest.lines().next().unwrap_or(rest);
    let mentions_relation = line
        .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .any(|word| word == "rel");
    match attributes(line) {
        Ok(parsed) if parsed.values.contains_key("rel") => Some(Ok(parsed)),
        Ok(_) => None,
        Err(error) if mentions_relation => Some(Err(error)),
        Err(_) => None,
    }
}

fn attributes(text: &str) -> Result<Attributes, String> {
    let mut rest = &text[1..];
    let mut values = Map::new();
    loop {
        rest = rest.trim_start_matches([' ', '\t']);
        if rest.starts_with('}') {
            return Ok(Attributes {
                values,
                consumed: text.len() - rest.len() + 1,
            });
        }
        let end = rest
            .find(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
            .unwrap_or(rest.len());
        if end == 0 {
            return Err("Write attributes as {rel=\"depends_on\" scope=\"context\"}.".into());
        }
        let key = &rest[..end];
        rest = rest[end..]
            .trim_start_matches([' ', '\t'])
            .strip_prefix('=')
            .ok_or("Each relation attribute requires = and a value.")?
            .trim_start_matches([' ', '\t']);
        let (value, consumed) = if rest.starts_with('"') {
            let mut stream = serde_json::Deserializer::from_str(rest).into_iter::<String>();
            let value = stream
                .next()
                .ok_or("Missing attribute value.")?
                .map_err(|error| format!("Invalid quoted attribute: {error}"))?;
            (value, stream.byte_offset())
        } else {
            let end = rest
                .find(|ch: char| ch.is_ascii_whitespace() || ch == '}')
                .unwrap_or(rest.len());
            if end == 0 {
                return Err("Missing attribute value.".into());
            }
            (rest[..end].to_owned(), end)
        };
        rest = &rest[consumed..];
        if !rest.starts_with([' ', '\t', '}']) {
            return Err("Separate attributes with whitespace and close them with }.".into());
        }
        if values.insert(key.into(), Value::String(value)).is_some() {
            return Err(format!("Duplicate relation attribute: {key}."));
        }
    }
}

#[cfg(test)]
mod model_tests;

#[cfg(test)]
mod tests;
