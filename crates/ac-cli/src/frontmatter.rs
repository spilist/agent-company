use serde::de::DeserializeOwned;

/// Absence is distinct from present YAML (including null) and malformed input.
/// The body is borrowed unchanged so consumers can retain source locations.
pub(crate) fn parse<T: DeserializeOwned>(markdown: &str) -> Result<(Option<T>, &str), String> {
    let source = markdown.strip_prefix('\u{feff}').unwrap_or(markdown);
    let mut lines = source.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return Ok((None, source));
    };
    let delimiter = |line: &str| line.trim_end_matches(['\r', '\n']) == "---";
    if !delimiter(first) {
        return Ok((None, source));
    }
    let start = first.len();
    let mut offset = start;
    for line in lines {
        if delimiter(line) {
            let value = serde_saphyr::from_str(&source[start..offset])
                .map_err(|error| format!("Correct the YAML frontmatter: {error}"))?;
            return Ok((Some(value), &source[offset + line.len()..]));
        }
        offset += line.len();
    }
    Err("Add a closing --- after the YAML frontmatter and before the document body.".into())
}
