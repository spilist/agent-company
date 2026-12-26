//! Read-only projections of the authored company vocabulary.
mod generated;
#[test]
fn every_translated_rule_matches_its_lean_definition_on_every_sample() {
    crate::test_lean::compare("company", &[("company", generated::rule)]);
}

#[cfg(test)]
mod concepts_generated;
#[cfg(test)]
mod tests;

use crate::storage::digest;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Catalogue {
    schema: String,
    status: String,
    title: String,
    meaning: String,
    sources: Vec<String>,
    concepts: BTreeMap<String, Concept>,
    relations: Vec<Relation>,
    views: Vec<View>,
    bindings: Vec<BTreeMap<String, String>>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Concept {
    label: String,
    kind: Kind,
    meaning: String,
    owns: String,
    contract: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Role,
    Record,
    Practice,
    View,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Relation {
    source: String,
    target: String,
    label: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct View {
    id: String,
    label: String,
    description: String,
    members: Vec<String>,
}

#[derive(Serialize)]
struct Projection<'a> {
    source: &'a str,
    sha256: String,
    catalogue: &'a Catalogue,
    views: Vec<ProjectedView<'a>>,
}

#[derive(Serialize)]
struct ProjectedView<'a> {
    id: &'a str,
    label: &'a str,
    description: &'a str,
    nodes: Vec<Node<'a>>,
    edges: Vec<&'a Relation>,
}

#[derive(Serialize)]
struct Node<'a> {
    id: &'a str,
    #[serde(flatten)]
    concept: &'a Concept,
}

fn identifier(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

fn parse(input: &str) -> Result<Catalogue, String> {
    let catalogue: Catalogue = serde_saphyr::from_str(input).map_err(|error| error.to_string())?;
    if catalogue.schema != "ac.company/v1" {
        return Err("Expected schema ac.company/v1".into());
    }
    if catalogue.concepts.is_empty() || catalogue.views.is_empty() {
        return Err("The catalogue needs concepts and views".into());
    }
    for text in [&catalogue.title, &catalogue.meaning, &catalogue.status] {
        if text.trim().is_empty() {
            return Err("Catalogue title, meaning and status must be nonempty".into());
        }
    }
    for (id, concept) in &catalogue.concepts {
        if !identifier(id) {
            return Err(format!("Invalid concept identifier: {id}"));
        }
        for text in [
            &concept.label,
            &concept.meaning,
            &concept.owns,
            &concept.contract,
        ] {
            if text.trim().is_empty() {
                return Err(format!("{id}: concept fields must be nonempty"));
            }
        }
    }
    let mut edges = BTreeSet::new();
    for edge in &catalogue.relations {
        if !catalogue.concepts.contains_key(&edge.source)
            || !catalogue.concepts.contains_key(&edge.target)
        {
            return Err(format!(
                "Unknown relation endpoint: {} -> {}",
                edge.source, edge.target
            ));
        }
        if edge.label.trim().is_empty() || !edges.insert((&edge.source, &edge.target, &edge.label))
        {
            return Err("Relation labels must be nonempty and assertions must be distinct".into());
        }
    }
    let mut views = BTreeSet::new();
    for view in &catalogue.views {
        if !identifier(&view.id)
            || !views.insert(&view.id)
            || view.label.trim().is_empty()
            || view.description.trim().is_empty()
            || view.members.is_empty()
        {
            return Err(format!("Invalid or duplicate view: {}", view.id));
        }
        let mut members = BTreeSet::new();
        for member in &view.members {
            if !catalogue.concepts.contains_key(member) || !members.insert(member) {
                return Err(format!("{}: unknown or duplicate member {member}", view.id));
            }
        }
    }
    for binding in &catalogue.bindings {
        if !binding
            .get("concept")
            .is_some_and(|id| catalogue.concepts.contains_key(id))
        {
            return Err("Binding must reference a known concept".into());
        }
    }
    Ok(catalogue)
}

fn project<'a>(catalogue: &'a Catalogue, source: &'a str, bytes: &[u8]) -> Projection<'a> {
    Projection {
        source,
        sha256: digest(bytes),
        catalogue,
        views: catalogue
            .views
            .iter()
            .map(|view| ProjectedView {
                id: &view.id,
                label: &view.label,
                description: &view.description,
                nodes: view
                    .members
                    .iter()
                    .map(|id| Node {
                        id,
                        concept: &catalogue.concepts[id],
                    })
                    .collect(),
                edges: catalogue
                    .relations
                    .iter()
                    .filter(|edge| generated::visible(&view.members, &edge.source, &edge.target))
                    .collect(),
            })
            .collect(),
    }
}

pub fn run(args: &[String]) -> Result<bool, String> {
    let help = "usage: ac company describe [--json] [CATALOGUE]\n\nRead the authored company vocabulary; default: docs/Company Vocabulary.yaml.\nValidate references before projecting each view's declared relations.\n--json includes complete definitions, views and the source SHA-256 for rendering.\nNo roster is queried and no runtime state is changed. This is a structure model.\nInvalid input emits no projection. Correct the source and run again.";
    if args == ["--help"] || args == ["-h"] || args == ["describe", "--help"] {
        println!("{help}");
        return Ok(true);
    }
    if args.first().map(String::as_str) != Some("describe") {
        return Err(help.into());
    }
    let mut json = false;
    let mut path = None;
    for arg in &args[1..] {
        if arg == "--json" && !json {
            json = true;
        } else if !arg.starts_with('-') && path.is_none() {
            path = Some(arg.as_str());
        } else {
            return Err(help.into());
        }
    }
    let path = path.unwrap_or("docs/Company Vocabulary.yaml");
    let input = fs::read_to_string(Path::new(path)).map_err(|error| format!("{path}: {error}"))?;
    let catalogue = parse(&input).map_err(|error| format!("{path}: {error}"))?;
    let projection = project(&catalogue, path, input.as_bytes());
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&projection).map_err(|error| error.to_string())?
        );
    } else {
        println!("{}\n\n{}\n", catalogue.title, catalogue.meaning);
        for (id, concept) in &catalogue.concepts {
            println!(
                "{} ({id})\n{}\nOwns: {}\nBoundary: {}\n",
                concept.label, concept.meaning, concept.owns, concept.contract
            );
        }
        for view in projection.views {
            println!("{}\n{}", view.label, view.description);
            for edge in view.edges {
                println!(
                    "  {} --{}--> {}",
                    catalogue.concepts[&edge.source].label,
                    edge.label,
                    catalogue.concepts[&edge.target].label
                );
            }
            println!();
        }
    }
    Ok(true)
}
