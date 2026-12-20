use super::Result;
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, fmt::Write, fs, path::Path};

pub(in crate::workspace) const SCREEN_PAGES: [&str; 6] = [
    "level0",
    "repository",
    "goal-board",
    "postit",
    "files",
    "links",
];
pub(in crate::workspace) const SCREEN_SIZES: [(&str, usize, usize); 2] =
    [("390x844-touch", 390, 844), ("1280x800", 1280, 800)];
const MANDATORY_RULES: [&str; 7] = [
    "no-horizontal-overflow",
    "no-redundant-shortcut",
    "squares-only",
    "no-unsourced-numbers",
    "no-duplicate-conversation",
    "board-counts-match",
    "no-boilerplate",
];

pub(in crate::workspace) fn retained_report_valid(screens: &[Value], markdown: &str) -> bool {
    let mut expected = String::from("# Look rules\n\n");
    for screen in screens {
        let (Some(name), Some(size)) = (screen["screen"].as_str(), screen["size"].as_str()) else {
            return false;
        };
        let Some(rules) = screen["rules"].as_array() else {
            return false;
        };
        writeln!(expected, "## {name} {size}").unwrap();
        let mut seen = BTreeSet::new();
        for rule in rules {
            let (Some(identity), Some(pass), Some(actual)) = (
                rule["rule"].as_str(),
                rule["pass"].as_bool(),
                rule["actual"].as_str(),
            ) else {
                return false;
            };
            let allowed = MANDATORY_RULES.contains(&identity)
                || (identity == "condition-lines-only" && name == "goal-board")
                || (identity == "touch-targets-44px" && size == "390x844-touch");
            if !allowed || !seen.insert(identity) {
                return false;
            }
            writeln!(
                expected,
                "- {} {identity}: {actual}",
                if pass { "pass" } else { "FAIL" }
            )
            .unwrap();
        }
        if !MANDATORY_RULES.iter().all(|rule| seen.contains(rule))
            || (name == "goal-board" && !seen.contains("condition-lines-only"))
        {
            return false;
        }
    }
    expected == markdown
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Screen {
    screen: String,
    size: String,
    file: String,
    overflow: i64,
    chrome: String,
    squares: Vec<String>,
    duplicate_thread: bool,
    board_counts: Vec<Count>,
    smallest_controls: Vec<Control>,
    shortcuts: Vec<Shortcut>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Shortcut {
    to: String,
    arrives: bool,
    destination_on_screen: bool,
}

#[derive(Deserialize)]
struct Count {
    count: Option<u64>,
    drawn: u64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Control {
    size: f64,
    width: f64,
    height: f64,
    min_width: String,
    min_height: String,
    display: String,
    name: String,
}

/// Writes `rules.json` and `rules.md` and returns the failed rules; the caller decides whether to print them.
pub(crate) fn report(
    origin: &str,
    out: &Path,
    input: &Path,
    complete: bool,
) -> Result<Vec<String>> {
    let readings: Vec<Screen> = serde_json::from_slice(&fs::read(input)?)?;
    let expected = SCREEN_PAGES
        .iter()
        .flat_map(|page| {
            SCREEN_SIZES.iter().map(move |(size, _, _)| {
                (
                    (*page).to_owned(),
                    (*size).to_owned(),
                    format!("{page}-{size}.png"),
                )
            })
        })
        .collect::<BTreeSet<_>>();
    let actual = readings
        .iter()
        .map(|screen| {
            (
                screen.screen.clone(),
                screen.size.clone(),
                screen.file.clone(),
            )
        })
        .collect::<BTreeSet<_>>();
    let valid_complete = complete && readings.len() == expected.len() && actual == expected;
    let core = expected
        .iter()
        .filter(|(screen, _, _)| screen == "level0" || screen == "links")
        .cloned()
        .collect::<BTreeSet<_>>();
    let valid_ordinary = !readings.is_empty()
        && readings.len() == actual.len()
        && actual.is_subset(&expected)
        && core.is_subset(&actual);
    if if complete {
        !valid_complete
    } else {
        !valid_ordinary
    } {
        return Err(format!(
            "The capture measured {} unique screen/size entries; expected supported filenames and level0 plus links at both sizes{}",
            actual.len(),
            if complete { " (and the complete landing set)" } else { "" }
        )
        .into());
    }
    if !complete {
        for screen in &readings {
            let expected = SCREEN_SIZES
                .iter()
                .find(|(size, _, _)| *size == screen.size)
                .ok_or("The capture used an unsupported screen size")?;
            let name = format!("{}-{}.png", screen.screen, screen.size);
            if screen.file != name {
                return Err(format!("Named {} instead of {name}", screen.file).into());
            }
            let bytes = fs::read(out.join(&name))
                .map_err(|error| format!("Missing captured photograph {name}: {error}"))?;
            super::png::pixels(&bytes, expected.1, expected.2).map_err(|_| {
                format!("{name} is not a complete {}x{} PNG", expected.1, expected.2)
            })?;
        }
    }
    let fraction = Regex::new(r"([0-9]+)\s*/\s*([0-9]+)")?;
    let number = Regex::new("[0-9]+")?;
    let more = Regex::new("(?i)[0-9]+ more conditions")?;
    // ASCII word boundaries, as the browser rule had, so Hangul beside the words still counts.
    let met = Regex::new(r"(?i)(?-u:\b)of [0-9]+ met(?-u:\b)")?;
    let mut screens = vec![];
    let mut failed = vec![];
    let mut md = String::from("# Look rules\n\n");
    for s in readings {
        writeln!(md, "## {} {}", s.screen, s.size)?;
        let mut rules = vec![];
        let mut add = |rule: &str, pass: bool, actual: String| {
            if !pass {
                failed.push(format!("FAIL {} {}: {rule} ({actual})", s.screen, s.size));
            }
            writeln!(
                md,
                "- {} {rule}: {actual}",
                if pass { "pass" } else { "FAIL" }
            )
            .unwrap();
            rules.push(json!({ "rule":rule,"pass":pass,"actual":actual }));
        };
        add(
            "no-horizontal-overflow",
            s.overflow <= 0,
            format!("scrollWidth - innerWidth = {}", s.overflow),
        );
        let stray: Vec<&str> = s
            .shortcuts
            .iter()
            .filter(|shortcut| !shortcut.arrives || shortcut.destination_on_screen)
            .map(|shortcut| shortcut.to.as_str())
            .collect();
        add(
            "no-redundant-shortcut",
            stray.is_empty(),
            if stray.is_empty() {
                format!(
                    "{} shortcut(s) on screen, each leading off screen",
                    s.shortcuts.len()
                )
            } else {
                format!(
                    "shortcut to {} has no destination or its destination is already on screen",
                    stray.join(", ")
                )
            },
        );
        add(
            "squares-only",
            !s.chrome.contains(['◇', '◆'])
                && s.squares.iter().all(|x| matches!(x.as_str(), "■" | "□")),
            format!(
                "squares seen: {}",
                if s.squares.is_empty() {
                    "none".into()
                } else {
                    s.squares.join(",")
                }
            ),
        );
        // Only standalone numbers on the same line can source a denominator.
        let mut missing = vec![];
        for line in s.chrome.lines() {
            let rest = fraction.replace_all(line, " ");
            for m in fraction.captures_iter(line) {
                if !number
                    .find_iter(&rest)
                    .any(|n| n.as_str().trim_start_matches('0') == m[2].trim_start_matches('0'))
                {
                    missing.push(m[0].to_owned());
                }
            }
        }
        add(
            "no-unsourced-numbers",
            missing.is_empty() && !more.is_match(&s.chrome),
            if missing.is_empty() {
                "every fraction is sourced on its line".into()
            } else {
                format!(
                    "unsourced fractions: {}",
                    missing[..missing.len().min(5)].join(",")
                )
            },
        );
        add(
            "no-duplicate-conversation",
            !s.duplicate_thread,
            "a conversation twice on one board".into(),
        );
        let mismatches = s
            .board_counts
            .iter()
            .filter_map(|b| {
                b.count
                    .filter(|&n| n != b.drawn)
                    .map(|n| format!("{n} but draws {}", b.drawn))
            })
            .collect::<Vec<_>>();
        add(
            "board-counts-match",
            mismatches.is_empty(),
            if s.board_counts.is_empty() {
                "no count lines".into()
            } else if mismatches.is_empty() {
                "each count line counts its drawn post-its".into()
            } else {
                format!("count line says {}", mismatches.join(", "))
            },
        );
        let banned = s.chrome.contains("Open board to write");
        add(
            "no-boilerplate",
            !banned,
            if banned {
                "boilerplate seen: Open board to write"
            } else {
                "no placeholder boilerplate"
            }
            .into(),
        );
        if s.size == "390x844-touch"
            && let Some(control) = s.smallest_controls.first()
        {
            let controls = s
                .smallest_controls
                .iter()
                .map(|c| {
                    format!(
                        "{}x{} (minW {}, minH {}, {}) {}",
                        c.width,
                        c.height,
                        c.min_width,
                        c.min_height,
                        c.display,
                        if c.name.is_empty() {
                            "unnamed"
                        } else {
                            &c.name
                        }
                    )
                })
                .collect::<Vec<_>>();
            add(
                "touch-targets-44px",
                control.size >= 44.,
                format!("smallest: {}", controls.join(", ")),
            );
        }
        if s.screen == "goal-board" {
            let count = met.is_match(&s.chrome);
            add(
                "condition-lines-only",
                !count,
                if count {
                    "a condition fraction in words"
                } else {
                    "conditions are lines, not counts"
                }
                .into(),
            );
        }
        screens.push(json!({"screen":s.screen,"size":s.size,"file":s.file,"rules":rules}));
    }
    fs::write(
        out.join("rules.json"),
        serde_json::to_vec_pretty(&json!({"origin":origin,"screens":screens}))?,
    )?;
    fs::write(out.join("rules.md"), md)?;
    Ok(failed)
}

#[cfg(test)]
mod tests;
