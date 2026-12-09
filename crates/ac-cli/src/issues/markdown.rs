use super::Result;
use super::generated::{self, Facts, RuleRow};
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::collections::{BTreeMap, BTreeSet};

pub fn facts(title: bool, design: bool, body: &str) -> Result<Facts> {
    let sections = sections(body)?;
    let section = |name: &str| sections.get(name).copied().unwrap_or_default();
    let (rows, rules) = if design {
        (
            table(section("Comparison"), generated::COMPARISON_COLUMNS)?,
            table(section(generated::RULES_SECTION), generated::RULE_COLUMNS)?,
        )
    } else {
        Default::default()
    };
    let complete =
        |row: &Vec<String>| row.len() == 3 && row.iter().all(|cell| !cell.trim().is_empty());
    let distinct: BTreeSet<_> = rows
        .iter()
        .filter_map(|row| row.first())
        .map(|name| name.trim().to_lowercase())
        .collect();
    let summary = section("");
    let filled =
        |row: &Vec<String>, cell: usize| row.get(cell).is_some_and(|s| !s.trim().is_empty());
    Ok(Facts {
        title,
        summary: matches!(
            Parser::new(summary).next(),
            Some(Event::Start(Tag::Paragraph))
        ) && meaningful(summary),
        design,
        existing_practice: meaningful(section(generated::PRACTICE_SECTION)),
        proposal: rows.first().is_some_and(complete),
        alternatives: if distinct.len() == rows.len() {
            rows.len().saturating_sub(1) as u64
        } else {
            0
        },
        comparison_evidence: !rows.is_empty() && rows.iter().all(complete),
        smaller_alternative: meaningful(section(generated::SMALLER_SECTION)),
        no_rules: paragraphs(section(generated::RULES_SECTION))
            .iter()
            .any(|text| text == generated::NO_RULES),
        placed: rules
            .iter()
            .map(|row| {
                generated::rule_row_placed(&RuleRow {
                    rule: filled(row, 0),
                    home: row.get(1).map(|s| s.trim().to_owned()).unwrap_or_default(),
                    reason: filled(row, 2),
                    test: filled(row, 3),
                })
            })
            .collect(),
        recommendation: meaningful(section("Recommendation")),
        acceptance: meaningful(section("Acceptance")),
    })
}

fn paragraphs(text: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut paragraph = None;
    for event in Parser::new_ext(text, Options::ENABLE_TABLES) {
        match event {
            Event::Start(Tag::Paragraph) => paragraph = Some(String::new()),
            Event::End(TagEnd::Paragraph) => result.extend(paragraph.take()),
            Event::Text(value) | Event::Code(value) if paragraph.is_some() => {
                paragraph.as_mut().unwrap().push_str(&value)
            }
            Event::SoftBreak | Event::HardBreak if paragraph.is_some() => {
                paragraph.as_mut().unwrap().push('\n')
            }
            _ => (),
        }
    }
    result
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

fn table(text: &str, columns: &[&str]) -> Result<Vec<Vec<String>>> {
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
    if tables > 1 || tables == 1 && header != columns {
        return Err(format!(
            "a design section must contain one table with the columns {}; start from ac issues template design or ac docs template design",
            columns.join(", ")
        )
        .into());
    }
    Ok(rows)
}
