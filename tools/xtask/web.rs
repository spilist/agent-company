use super::{
    Result, ac, cargo, command, env, fs, output,
    pins::NPM,
    prepare, run, suite,
    suites::{Check, SHARES, Suite},
};
use std::{io::Seek, path::Path, sync::OnceLock};

fn own() -> Result {
    if Path::new("web/node_modules").is_symlink() {
        return Err("web/node_modules is shared. Run cargo xtask web-share.".into());
    }
    Ok(())
}

fn resolve_npm() -> Result<String> {
    let version = |npm: &str| output(command(npm).arg("--version"));
    if version("npm").is_ok_and(|version| version == NPM) {
        return Ok("npm".into());
    }
    let paths = output(command("npm").args([
        "exec",
        "--yes",
        &format!("--package=npm@{NPM}"),
        "--",
        "printenv",
        "PATH",
    ]))?;
    let binary = env::split_paths(&paths)
        .map(|directory| directory.join("npm"))
        .find(|path| path.is_file())
        .ok_or("Pinned npm did not supply an executable")?;
    let binary = binary.to_str().ok_or("Invalid npm path")?;
    if version(binary)? != NPM {
        return Err(format!("npm must report {NPM} after resolving the pin").into());
    }
    Ok(binary.into())
}

pub(super) fn pinned_npm() -> Result<&'static str> {
    static PINNED: OnceLock<std::result::Result<String, String>> = OnceLock::new();
    PINNED
        .get_or_init(|| resolve_npm().map_err(|error| error.to_string()))
        .as_ref()
        .map(String::as_str)
        .map_err(|error| error.clone().into())
}

pub fn npm(dir: &str, args: &[&str]) -> Result {
    if dir == "web" {
        own()?;
    }
    run(command(pinned_npm()?).args(["--prefix", dir]).args(args))
}

pub fn browser(args: &[&str]) -> Result {
    own()?;
    if !Path::new("web/node_modules/.bin/playwright").is_file() {
        return Err("Run cargo xtask web-bootstrap or web-share before installing browsers".into());
    }
    run(command("node_modules/.bin/playwright")
        .current_dir("web")
        .args(args))
}

fn view(binary: &str, name: &str, action: &str, args: &[&str]) -> Result {
    own()?;
    fs::create_dir_all("web/build")?;
    let path = format!("web/build/{name}.json");
    let temp = format!("{path}.new");
    run(command(binary)
        .arg(name)
        .args(args)
        .stdout(fs::File::create(&temp)?))?;
    fs::rename(temp, path)?;
    npm("web", &["run", action])
}

pub fn company() -> Result {
    company_from(&ac()?)
}

fn company_from(binary: &str) -> Result {
    let source =
        env::var("COMPANY_SOURCE").unwrap_or_else(|_| "docs/Company Vocabulary.yaml".into());
    view(binary, "company", "build", &["describe", "--json", &source])
}

pub fn journal(store: &str, task: &[&str]) -> Result {
    view(
        &ac()?,
        "journal",
        "journal",
        &[&["show", store][..], task].concat(),
    )
}

pub fn workspace() -> Result {
    npm("web", &["run", "workspace"])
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
    npm("web", &["run", "lint"])
}

pub fn lint_only() -> Result {
    own()?;
    lint(&ac()?)
}

pub fn checks() -> Result {
    let binary = super::phase("Web ac binary", ac)?;
    checks_with(&binary)
}

pub(super) fn builds(binary: &str) -> Result {
    super::phase("Web builds", || {
        company_from(binary)?;
        workspace()
    })
}

pub(super) fn checks_with(binary: &str) -> Result {
    builds(binary)?;
    super::phase("Web lint and check", || {
        lint(binary)?;
        // svelte-check --tsgo does not prune outputs of deleted components outside --incremental.
        match fs::remove_dir_all("web/.svelte-kit/.svelte-check") {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        npm("web", &["run", "check"])
    })
}

pub fn verify(hosted: bool) -> Result {
    checks()?;
    playwright(hosted)
}

const FORBID_ONLY: &str = "--forbid-only";
const PLAYWRIGHT_OUTPUT: &str = "--output=../target/web-test-results/playwright";

pub(super) fn playwright_arguments(hosted: bool, scope: &str) -> Vec<String> {
    let mut args = vec!["test".to_string(), FORBID_ONLY.into()];
    if !matches!(scope, "all" | "") {
        args.extend(scope.split(' ').map(|p| format!("{}$", literal(p))));
    }
    if !hosted {
        args.push(format!("--workers={}", super::generated::browser_workers()));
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

pub(super) fn spec_checks(
    suites: &mut Vec<Suite>,
    skipped: &mut Vec<String>,
) -> Result<Vec<Check>> {
    const WORKERS: usize = 2;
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
    suites.push(Suite {
        name: "playwright".into(),
        owed: chosen.clone(),
    });
    let check = |spec: String| -> Result<Check> {
        Ok(Check {
            name: format!("playwright {spec}"),
            dir: dir.clone(),
            program: "node_modules/.bin/playwright".into(),
            args: vec![
                "test".into(),
                FORBID_ONLY.into(),
                only(&dir, &spec)?,
                format!("--workers={WORKERS}"),
                format!("{PLAYWRIGHT_OUTPUT}/{}", spec.replace('/', "-")),
            ],
            workers: WORKERS,
            browsers: WORKERS,
            shares: WORKERS * SHARES,
            suite: "playwright".into(),
            owed: vec![spec],
        })
    };
    chosen.into_iter().map(check).collect()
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
