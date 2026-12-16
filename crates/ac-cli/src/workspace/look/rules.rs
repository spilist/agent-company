use super::Result;
use regex::Regex;
use serde::Deserialize;
use serde_json::json;
use std::{fmt::Write, fs, path::Path};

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

pub(super) fn report(origin: &str, out: &Path, input: &Path) -> Result<()> {
    let readings: Vec<Screen> = serde_json::from_slice(&fs::read(input)?)?;
    let fraction = Regex::new(r"([0-9]+)\s*/\s*([0-9]+)")?;
    let number = Regex::new("[0-9]+")?;
    let more = Regex::new("(?i)[0-9]+ more conditions")?;
    let met = Regex::new(r"(?i)\bof [0-9]+ met\b")?;
    let mut screens = vec![];
    let mut md = String::from("# Look rules\n\n");
    for s in readings {
        writeln!(md, "## {} {}", s.screen, s.size)?;
        let mut rules = vec![];
        let mut add = |rule: &str, pass: bool, actual: String| {
            if !pass {
                println!("FAIL {} {}: {rule} ({actual})", s.screen, s.size)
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
    Ok(())
}
