use super::{
    Result, ac, cargo, command, env, fs, generated, prepare, run, suite,
    suites::{Check, SHARES, Suite},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Seek,
    path::Path,
    process::Command,
};

const MISSING: &str = "pnpm is not on PATH. Install it from https://pnpm.io/installation; package.json pins its version";

pub(super) fn pnpm(dir: &str, args: &[&str]) -> Result<Command> {
    let mut cmd = command("pnpm");
    cmd.current_dir(dir).args(args);
    let path = cmd.get_envs().find(|(key, _)| *key == "PATH");
    if !path
        .and_then(|(_, value)| value)
        .is_some_and(|dirs| env::split_paths(dirs).any(|dir| dir.join("pnpm").is_file()))
    {
        return Err(MISSING.into());
    }
    Ok(cmd)
}

fn script(name: &str) -> Result {
    prepare::own(&["web/node_modules"])?;
    run(&mut pnpm("web", &["run", name])?)
}

pub fn browser(args: &[&str]) -> Result {
    if !Path::new("web/node_modules/.bin/playwright").is_file() {
        return Err("Run cargo xtask web-bootstrap before installing browsers".into());
    }
    run(command("node_modules/.bin/playwright")
        .current_dir("web")
        .args(args))
}

pub fn workspace() -> Result {
    script("workspace")
}

fn lint(binary: &str) -> Result {
    run(command(binary).args(["docs", "notices"]))?;
    let mut styles = tempfile::tempfile()?;
    run(command("node")
        .current_dir("web")
        .args(["render.ts", "styles"])
        .stdout(styles.try_clone()?))?;
    styles.rewind()?;
    run(command(binary).args(["docs", "styles"]).stdin(styles))?;
    script("lint")
}

pub fn lint_only() -> Result {
    lint(&ac()?)
}

pub fn checks() -> Result {
    let binary = super::phase("Web ac binary", ac)?;
    builds()?;
    super::phase("Web lint and check", || lints(&binary))
}

pub(super) fn builds() -> Result {
    super::phase("Web builds", workspace)
}

pub(super) fn lints(binary: &str) -> Result {
    lint(binary)?;
    // svelte-check --tsgo does not prune outputs of deleted components outside --incremental.
    match fs::remove_dir_all("web/.svelte-kit/.svelte-check") {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    script("check")
}

pub fn verify() -> Result {
    checks()?;
    playwright(None)
}

pub fn hosted() -> Result {
    let (part, parts) = super::ci::part("web")?;
    if part == parts {
        checks()?;
    } else if env::var("AC_PLAYWRIGHT").as_deref() != Ok("none") {
        super::phase("Web ac binary", ac)?;
        builds()?;
    }
    playwright(Some(&format!("--shard={part}/{parts}")))
}

const PLAYWRIGHT: &str = "node_modules/.bin/playwright";
const FORBID_ONLY: &str = "--forbid-only";
const PLAYWRIGHT_OUTPUT: &str = "--output=../target/web-test-results/playwright";

pub(super) fn playwright_arguments(shard: Option<&str>, scope: &str) -> Vec<String> {
    let mut args = vec!["test".to_string(), FORBID_ONLY.into()];
    if !matches!(scope, "all" | "") {
        args.extend(scope.split(' ').map(|p| format!("{}$", literal(p))));
    }
    args.push(shard.map_or_else(
        || format!("--workers={}", generated::browser_workers()),
        Into::into,
    ));
    args.push(PLAYWRIGHT_OUTPUT.to_string());
    args
}

pub(super) fn cases() -> Result {
    let found =
        listed("Listing tests:\n  a.spec.ts:3:1 › one\n  a.spec.ts:3:1 › one\nTotal: 2 tests")?;
    assert_eq!(found["tests/a.spec.ts:3:1 › one"], 2);
    assert!(listed("Listing tests:\n  a.spec.ts:3:1 › one\nTotal: 2 tests").is_err());
    Ok(())
}

fn literal(text: &str) -> String {
    let mut pattern = String::new();
    for letter in text.chars() {
        if r"\^$.*+?()[]{}|".contains(letter) {
            pattern.push('\\');
        }
        pattern.push(letter);
    }
    pattern
}

fn only(web: &Path, spec: &str) -> Result<String> {
    let file = web.join(spec);
    let file = file.to_str().ok_or("Invalid spec path")?;
    Ok(format!("/^{}$/", literal(file)))
}

fn listed(text: &str) -> Result<BTreeMap<String, usize>> {
    let (mut inside, mut total, mut found) = (false, None, BTreeMap::new());
    for line in text.lines() {
        let line = line.trim();
        if line == "Listing tests:" {
            inside = true;
            continue;
        }
        if let Some(rest) = line.strip_prefix("Total: ") {
            if inside {
                total = rest.split_whitespace().next().and_then(|n| n.parse().ok());
            }
            break;
        }
        let valid = inside
            && line.split_once(" › ").is_some_and(|(place, _)| {
                let mut parts = place.rsplitn(3, ':');
                parts.next().is_some_and(|v| v.parse::<usize>().is_ok())
                    && parts.next().is_some_and(|v| v.parse::<usize>().is_ok())
                    && parts.next().is_some_and(|v| !v.is_empty())
            });
        if valid {
            *found.entry(format!("tests/{line}")).or_insert(0) += 1;
        }
    }
    let count: usize = found.values().sum();
    if total != Some(count) {
        return Err(format!("Playwright listed {total:?} tests but named {count}").into());
    }
    Ok(found)
}

pub(super) fn spec_checks(
    suites: &mut Vec<Suite>,
    skipped: &mut Vec<String>,
) -> Result<Vec<Check>> {
    let scope = super::ci::local_playwright_scope();
    let named: BTreeSet<String> = match scope.as_str() {
        "none" => return Ok(Vec::new()),
        "all" | "" => BTreeSet::new(),
        named => named.split(' ').map(str::to_owned).collect(),
    };
    let dir = env::current_dir()?.join("web");
    let mut list = suite(PLAYWRIGHT, false)?;
    list.current_dir(&dir).args(["test", "--list"]);
    let made = super::capture(&mut list)?;
    if !made.status.success() {
        return Err(format!(
            "Playwright listing failed: {}",
            String::from_utf8_lossy(&made.stderr)
        )
        .into());
    }
    let found = listed(&String::from_utf8(made.stderr)?)?;
    let specs: BTreeSet<String> = found
        .keys()
        .filter_map(|id| id.split_once(':').map(|(file, _)| file.to_owned()))
        .collect();
    let chosen = if named.is_empty() {
        specs.clone()
    } else {
        named
    };
    if let Some(spec) = chosen.difference(&specs).next() {
        return Err(format!("Playwright lists no tests for {spec}").into());
    }
    for spec in specs.difference(&chosen) {
        skipped.push(format!("playwright {spec} (no changed path reaches it)"));
    }
    let owed = found
        .iter()
        .filter(|(id, _)| {
            id.split_once(':')
                .is_some_and(|(file, _)| chosen.contains(file))
        })
        .flat_map(|(id, count)| std::iter::repeat_n(id.clone(), *count))
        .collect();
    suites.push(Suite {
        name: "playwright".into(),
        owed,
    });
    const WORKERS: usize = 2;
    let mut checks = Vec::new();
    for spec in chosen {
        let tests: usize = found
            .iter()
            .filter(|(id, _)| id.starts_with(&format!("{spec}:")))
            .map(|(_, count)| *count)
            .sum();
        let parts = tests.div_ceil(14);
        for part in 1..=parts {
            checks.push(Check {
                name: format!("playwright {spec} {part}/{parts}"),
                dir: dir.clone(),
                program: PLAYWRIGHT.into(),
                args: vec![
                    "test".into(),
                    FORBID_ONLY.into(),
                    only(&dir, &spec)?,
                    format!("--workers={WORKERS}"),
                    format!("--shard={part}/{parts}"),
                    format!("{PLAYWRIGHT_OUTPUT}/{}-{part}", spec.replace('/', "-")),
                ],
                workers: WORKERS,
                shares: WORKERS * SHARES,
                suite: "playwright".into(),
            });
        }
    }
    Ok(checks)
}

pub fn playwright(shard: Option<&str>) -> Result {
    let hosted = shard.is_some();
    let scope = if hosted {
        env::var("AC_PLAYWRIGHT").unwrap_or_else(|_| "all".into())
    } else {
        super::ci::local_playwright_scope()
    };
    if scope == "none" {
        eprintln!("Playwright skipped: no changed path can reach the screen (scope none)");
        return Ok(());
    }
    if !matches!(scope.as_str(), "all" | "") {
        eprintln!("Playwright scope: {scope}");
    }
    let mut cmd = suite("node_modules/.bin/playwright", hosted)?;
    cmd.current_dir("web");
    cmd.args(playwright_arguments(shard, &scope));
    super::phase("Playwright", || run(&mut cmd))
}

pub fn webkit() -> Result {
    prepare::web()?;
    cargo(&["build", "--locked"])?;
    workspace()?;
    browser(&["install", "webkit"])?;
    browser(&[
        "test",
        "--browser=webkit",
        "--workers=2",
        r"phone-.*\.spec\.ts",
    ])
}
