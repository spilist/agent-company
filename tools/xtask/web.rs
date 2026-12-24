use super::{
    Result, ac, cargo, command, env, fs, output, prepare, run, suite,
    suites::{Check, SHARES, Suite},
};
use std::{io::Seek, path::Path, process::Command};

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

pub fn company() -> Result {
    company_from(&ac()?)
}

fn company_from(binary: &str) -> Result {
    let source =
        env::var("COMPANY_SOURCE").unwrap_or_else(|_| "docs/Company Vocabulary.yaml".into());
    prepare::own(&["web/node_modules"])?;
    fs::create_dir_all("web/build")?;
    let temp = "web/build/company.json.new";
    run(command(binary)
        .args(["company", "describe", "--json", &source])
        .stdout(fs::File::create(temp)?))?;
    fs::rename(temp, "web/build/company.json")?;
    script("build")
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
    builds(&binary)?;
    super::phase("Web lint and check", || lints(&binary))
}

pub(super) fn builds(binary: &str) -> Result {
    super::phase("Web builds", || {
        company_from(binary)?;
        workspace()
    })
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

pub fn verify(hosted: bool) -> Result {
    checks()?;
    playwright(hosted)
}

const PLAYWRIGHT: &str = "node_modules/.bin/playwright";
const FORBID_ONLY: &str = "--forbid-only";
const PLAYWRIGHT_OUTPUT: &str = "--output=../target/web-test-results/playwright";

pub(super) fn playwright_arguments(hosted: bool, scope: &str) -> Vec<String> {
    let mut args = vec!["test".to_string(), FORBID_ONLY.into()];
    if !matches!(scope, "all" | "") {
        args.extend(scope.split(' ').map(|p| format!("{}$", literal(p))));
    }
    if !hosted {
        args.push("--workers=4".into());
    }
    args.push(PLAYWRIGHT_OUTPUT.to_string());
    args
}

pub(super) fn cases() -> Result {
    for hosted in [false, true] {
        let args = playwright_arguments(hosted, "all");
        let outputs: Vec<_> = args
            .iter()
            .filter(|arg| arg.starts_with("--output="))
            .collect();
        assert_eq!(outputs, [PLAYWRIGHT_OUTPUT], "{args:?}");
        assert!(args.contains(&FORBID_ONLY.into()), "{args:?}");
        let output = Path::new(PLAYWRIGHT_OUTPUT.trim_start_matches("--output="));
        assert_eq!(
            output.parent(),
            Some(Path::new("../target/web-test-results"))
        );
    }
    assert_eq!(
        only(Path::new("/w (1)/web"), "tests/theme+.spec.ts")?,
        r"/^/w \(1\)/web/tests/theme\+\.spec\.ts$/"
    );
    assert_eq!(
        literal(r"\^$.*+?()[]{}|a/-_"),
        r"\\\^\$\.\*\+\?\(\)\[\]\{\}\|a/-_"
    );
    for end in [
        "js", "ts", "mjs", "cjs", "mts", "cts", "jsx", "tsx", "TS", "Mts",
    ] {
        for kind in ["spec", "test", "Spec", "TEST"] {
            assert!(
                test_file(&format!("web/tests/a.{kind}.{end}")),
                "{kind} {end}"
            );
        }
    }
    for other in [
        "a.ts",
        "a-spec.ts",
        "a.spec.md",
        "a.spec.ts.bak",
        "a.specs.ts",
    ] {
        assert!(!test_file(other), "{other}");
    }
    let listed =
        "Listing tests:\n  a.spec.ts:3:1 › one\n  a.spec.ts:9:1 › b.spec.ts:1:1\nTotal: 2 tests";
    assert_eq!(tests_of(listed, "tests/a.spec.ts")?, 2);
    assert!(tests_of(listed, "tests/b.spec.ts").is_err());
    let temp = tempfile::tempdir()?;
    let tests = temp.path().join("web/tests/Deep");
    fs::create_dir_all(&tests)?;
    fs::write(tests.join("a.Spec.ts"), "")?;
    fs::write(tests.join("fixture.ts"), "")?;
    let mut found = Vec::new();
    specs(temp.path(), &mut found)?;
    assert_eq!(found.len(), 1);
    assert!(found[0].ends_with("Deep/a.Spec.ts"));
    let local = playwright_arguments(false, "tests/a.spec.ts");
    assert!(
        local.iter().any(|arg| arg.starts_with("--workers=")),
        "{local:?}"
    );
    let hosted = playwright_arguments(true, "tests/a.spec.ts");
    assert!(
        hosted.contains(&r"tests/a\.spec\.ts$".to_string()),
        "{hosted:?}"
    );
    assert!(
        !hosted.iter().any(|arg| arg.starts_with("--workers=")),
        "{hosted:?}"
    );
    Ok(())
}

fn test_file(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let stem = ["ts", "tsx", "js", "jsx"].iter().find_map(|end| {
        let stem = name.strip_suffix(end)?;
        let stem = stem.strip_suffix(['m', 'c']).unwrap_or(stem);
        stem.strip_suffix('.')
    });
    stem.is_some_and(|stem| stem.ends_with(".spec") || stem.ends_with(".test"))
}

fn specs(dir: &Path, found: &mut Vec<String>) -> Result {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            specs(&path, found)?;
            continue;
        }
        let name = path.to_str().ok_or("Invalid spec name")?;
        if test_file(name) {
            found.push(name.strip_prefix("web/").unwrap_or(name).into());
        }
    }
    found.sort();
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

fn tests_of(listed: &str, spec: &str) -> Result<usize> {
    let place = format!("{}:", spec.strip_prefix("tests/").unwrap_or(spec));
    let tests = listed.lines().map(str::trim_start);
    match tests.filter(|line| line.starts_with(&place)).count() {
        0 => Err(format!("{spec} lists no tests, so none can be shown to run").into()),
        tests => Ok(tests),
    }
}

pub(super) fn spec_checks(
    suites: &mut Vec<Suite>,
    skipped: &mut Vec<String>,
) -> Result<Vec<Check>> {
    let mut all = Vec::new();
    specs(Path::new("web/tests"), &mut all)?;
    let scope = super::ci::local_playwright_scope();
    let chosen: Vec<_> = match scope.as_str() {
        "none" => Vec::new(),
        "all" | "" => all.clone(),
        named => named.split(' ').map(str::to_owned).collect(),
    };
    if let Some(unknown) = chosen.iter().find(|spec| !all.contains(spec)) {
        return Err(format!("Playwright scope names the unknown spec {unknown}").into());
    }
    for spec in all.iter().filter(|spec| !chosen.contains(spec)) {
        skipped.push(format!("playwright {spec} (no changed path reaches it)"));
    }
    let dir = env::current_dir()?.join("web");
    let listed = output(
        command(PLAYWRIGHT)
            .current_dir(&dir)
            .args(["test", "--list"]),
    )?;
    let counts: Vec<_> = chosen
        .iter()
        .map(|spec| tests_of(&listed, spec))
        .collect::<Result<_>>()?;
    suites.push(Suite {
        name: "playwright".into(),
        owed: chosen.clone(),
    });
    const WORKERS: usize = 2;
    let mut checks = Vec::new();
    for (spec, tests) in chosen.into_iter().zip(counts) {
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
                owed: vec![spec.clone()],
            });
        }
    }
    Ok(checks)
}

pub fn playwright(hosted: bool) -> Result {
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
    cmd.args(playwright_arguments(hosted, &scope));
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
