#[derive(Clone, Debug)]
pub struct Facts {
    pub kind: &'static str,
    pub language: Option<&'static str>,
    pub inside: bool,
    pub file_lines: Option<u64>,
    pub name_chars: Option<u64>,
    pub extension_count: Option<u64>,
    pub directory_files: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub rule: &'static str,
    pub severity: u64,
}

pub fn classify(facts: &Facts) -> Option<Finding> {
    let language = facts.language?;
    if matches!(facts.kind, "command" | "file")
        && !facts.inside
        && matches!(language, "Python" | "JavaScript" | "Ruby" | "PHP" | "Perl")
    {
        return Some(Finding {
            rule: "external-script",
            severity: 90,
        });
    }
    if facts.inside && facts.file_lines.is_some_and(|lines| lines > 500) {
        return Some(Finding {
            rule: "long-file",
            severity: 80,
        });
    }
    if facts.inside && facts.name_chars.is_some_and(|chars| chars > 80) {
        return Some(Finding {
            rule: "long-name",
            severity: 70,
        });
    }
    if facts.inside && facts.directory_files.is_some_and(|files| files > 40) {
        return Some(Finding {
            rule: "crowded-directory",
            severity: 60,
        });
    }
    if facts.inside
        && facts.extension_count.is_some_and(|files| files <= 2)
        && facts.file_lines.is_some_and(|lines| lines >= 40)
    {
        return Some(Finding {
            rule: "new-format",
            severity: 50,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            kind: "file",
            language: Some("Rust"),
            inside: true,
            file_lines: Some(100),
            name_chars: Some(20),
            extension_count: Some(100),
            directory_files: Some(10),
        }
    }

    #[test]
    fn outside_python_command_is_selected_and_a_justified_inside_fixture_is_not() {
        let mut outside = facts();
        outside.kind = "command";
        outside.language = Some("Python");
        outside.inside = false;
        assert_eq!(classify(&outside).unwrap().rule, "external-script");
        assert!(classify(&facts()).is_none());
    }

    #[test]
    fn each_objective_threshold_is_an_independent_counterexample() {
        let mut long = facts();
        long.file_lines = Some(501);
        assert_eq!(classify(&long).unwrap().rule, "long-file");
        let mut name = facts();
        name.name_chars = Some(81);
        assert_eq!(classify(&name).unwrap().rule, "long-name");
        let mut crowded = facts();
        crowded.directory_files = Some(41);
        assert_eq!(classify(&crowded).unwrap().rule, "crowded-directory");
        let mut format = facts();
        format.extension_count = Some(2);
        format.file_lines = Some(40);
        assert_eq!(classify(&format).unwrap().rule, "new-format");
    }
}
