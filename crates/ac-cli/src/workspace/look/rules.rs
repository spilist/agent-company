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

/// Writes `rules.json` and `rules.md` and returns the failed rules; the caller decides whether to print them.
pub(super) fn report(origin: &str, out: &Path, input: &Path) -> Result<Vec<String>> {
    let readings: Vec<Screen> = serde_json::from_slice(&fs::read(input)?)?;
    // The driver always reads level 0 and the links index at both sizes.
    if readings.is_empty() {
        return Err("The capture script measured no screens".into());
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

#[test]
fn each_rule_fails_on_its_own_reading_and_a_clean_screen_passes() {
    let dir = tempfile::tempdir().unwrap();
    let control = |size: f64| json!({"size":size,"width":size,"height":size,"minWidth":"0px","minHeight":"0px","display":"block","name":"x"});
    use serde_json::Value;
    let screen = |screen: &str,
                  size: &str,
                  overflow: i64,
                  chrome: &str,
                  squares: &[&str],
                  duplicate: bool,
                  counts: Value,
                  smallest: f64| {
        json!({"screen":screen,"size":size,"file":"f.png","overflow":overflow,"chrome":chrome,"squares":squares,"duplicateThread":duplicate,"boardCounts":counts,"smallestControls":[control(smallest)]})
    };
    let readings = json!([
        screen(
            "level0",
            "390x844-touch",
            0,
            "74 reported · 18/74\nproof 3 met",
            &["■", "□"],
            false,
            json!([{"count":2,"drawn":2}]),
            44.
        ),
        screen(
            "goal-board",
            "390x844-touch",
            3,
            "◆ 3/7\n2 more conditions\nOpen board to write\n목표of 3 met",
            &["◇"],
            true,
            json!([{"count":3,"drawn":2}]),
            30.
        ),
        screen(
            "goal-board",
            "1280x800",
            0,
            "of 3 met입니다",
            &[],
            false,
            json!([]),
            10.
        ),
        screen(
            "goal-board",
            "1280x800",
            0,
            "proof 3 met",
            &[],
            false,
            json!([]),
            10.
        ),
    ]);
    let input = dir.path().join("measurements.json");
    fs::write(&input, readings.to_string()).unwrap();
    let failed = report("http://o", dir.path(), &input).unwrap();
    assert!(
        !failed.iter().any(|f| f.starts_with("FAIL level0 ")),
        "{failed:?}"
    );
    let phone: Vec<_> = failed
        .iter()
        .filter(|f| f.starts_with("FAIL goal-board 390x844-touch: "))
        .map(|f| {
            f["FAIL goal-board 390x844-touch: ".len()..]
                .split(' ')
                .next()
                .unwrap()
        })
        .collect();
    assert_eq!(
        phone,
        [
            "no-horizontal-overflow",
            "squares-only",
            "no-unsourced-numbers",
            "no-duplicate-conversation",
            "board-counts-match",
            "no-boilerplate",
            "touch-targets-44px",
            "condition-lines-only",
        ]
    );
    // The desktop reading has no touch rule; only the trailing Hangul case fails.
    let desktop: Vec<_> = failed.iter().filter(|f| f.contains("1280x800")).collect();
    assert_eq!(desktop.len(), 1, "{failed:?}");
    assert!(desktop[0].contains("condition-lines-only"));
    let written: Value =
        serde_json::from_slice(&fs::read(dir.path().join("rules.json")).unwrap()).unwrap();
    assert_eq!(written["screens"].as_array().unwrap().len(), 4);
    assert!(
        fs::read_to_string(dir.path().join("rules.md"))
            .unwrap()
            .contains("- FAIL squares-only")
    );
    fs::write(&input, "[]").unwrap();
    assert!(report("http://o", dir.path(), &input).is_err());
}
