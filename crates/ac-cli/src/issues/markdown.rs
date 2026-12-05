use super::{Draft, Facts, Result};
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::collections::{BTreeMap, BTreeSet};

pub fn facts(draft: &Draft) -> Result<Facts> {
    let sections = sections(&draft.body)?;
    let design = draft
        .labels
        .iter()
        .any(|label| label.eq_ignore_ascii_case("design"));
    let comparison = sections.get("Comparison").copied().unwrap_or_default();
    let rows = if design {
        comparison_rows(comparison)?
    } else {
        Vec::new()
    };
    let complete =
        |row: &Vec<String>| row.len() == 3 && row.iter().all(|cell| !cell.trim().is_empty());
    let distinct: BTreeSet<_> = rows
        .iter()
        .filter_map(|row| row.first())
        .map(|name| name.trim().to_lowercase())
        .collect();
    let summary = sections.get("").copied().unwrap_or_default();
    Ok(Facts {
        title: !draft.title.trim().is_empty(),
        summary: matches!(
            Parser::new(summary).next(),
            Some(Event::Start(Tag::Paragraph))
        ) && meaningful(summary),
        design,
        proposal: rows.first().is_some_and(complete),
        alternatives: if distinct.len() == rows.len() {
            rows.len().saturating_sub(1)
        } else {
            0
        },
        comparison_evidence: !rows.is_empty() && rows.iter().all(complete),
        recommendation: sections
            .get("Recommendation")
            .is_some_and(|text| meaningful(text)),
        acceptance: sections
            .get("Acceptance")
            .is_some_and(|text| meaningful(text)),
    })
}

fn meaningful(text: &str) -> bool {
    Parser::new(text).any(|event| matches!(event, Event::Text(value) | Event::Code(value) if !value.trim().is_empty()))
}

fn sections(body: &str) -> Result<BTreeMap<String, &str>> {
    let mut headings = vec![(String::new(), 0, 0)];
    let mut depth = 0;
    let mut heading = None;
    for (event, range) in Parser::new(body).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading {
                level: HeadingLevel::H2,
                ..
            }) if depth == 0 => {
                heading = Some((String::new(), range.start, range.end));
                depth += 1;
            }
            Event::Start(_) => depth += 1,
            Event::End(TagEnd::Heading(HeadingLevel::H2)) if heading.is_some() => {
                headings.push(heading.take().unwrap());
                depth -= 1;
            }
            Event::End(_) => depth -= 1,
            Event::Text(value) | Event::Code(value) if heading.is_some() => {
                heading.as_mut().unwrap().0.push_str(&value)
            }
            _ => (),
        }
    }
    let mut result = BTreeMap::new();
    for (index, (name, _, end)) in headings.iter().enumerate() {
        let next = headings
            .get(index + 1)
            .map_or(body.len(), |(_, start, _)| *start);
        if result
            .insert(name.trim().to_owned(), &body[*end..next])
            .is_some()
        {
            return Err(format!("section {name} must occur only once").into());
        }
    }
    Ok(result)
}

fn comparison_rows(text: &str) -> Result<Vec<Vec<String>>> {
    let mut tables = 0;
    let mut header = Vec::new();
    let mut rows = Vec::new();
    let mut row = None;
    let mut cell = None;
    for event in Parser::new_ext(text, Options::ENABLE_TABLES) {
        match event {
            Event::Start(Tag::Table(_)) => tables += 1,
            Event::Start(Tag::TableHead) => row = Some(Vec::new()),
            Event::Start(Tag::TableRow) => row = Some(Vec::new()),
            Event::Start(Tag::TableCell) if row.is_some() => cell = Some(String::new()),
            Event::Text(value) | Event::Code(value) if cell.is_some() => {
                cell.as_mut().unwrap().push_str(&value)
            }
            Event::SoftBreak | Event::HardBreak if cell.is_some() => {
                cell.as_mut().unwrap().push(' ')
            }
            Event::End(TagEnd::TableCell) if cell.is_some() => {
                row.as_mut().unwrap().push(cell.take().unwrap())
            }
            Event::End(TagEnd::TableRow) => rows.push(row.take().unwrap()),
            Event::End(TagEnd::TableHead) => header = row.take().unwrap(),
            _ => (),
        }
    }
    if tables > 1 {
        return Err("Comparison must contain one comparison table".into());
    }
    if tables == 1 && header != super::generated::COMPARISON_COLUMNS {
        return Err(format!(
            "Comparison columns must be {}; use ac issues template design",
            super::generated::COMPARISON_COLUMNS.join(", ")
        )
        .into());
    }
    Ok(rows)
}
