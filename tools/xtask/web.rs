use super::{Result, ac, cargo, command, env, fs, output, pins::NPM, prepare, run, suite};
use std::{path::Path, sync::OnceLock};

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

pub fn npm(dir: &str, args: &[&str]) -> Result {
    if dir == "web" {
        own()?;
    }
    static PINNED: OnceLock<std::result::Result<String, String>> = OnceLock::new();
    let npm = PINNED
        .get_or_init(|| resolve_npm().map_err(|error| error.to_string()))
        .as_ref()
        .map_err(|error| error.clone())?;
    run(command(npm).args(["--prefix", dir]).args(args))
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

fn view(name: &str, action: &str, args: &[&str]) -> Result {
    own()?;
    fs::create_dir_all("web/build")?;
    let path = format!("web/build/{name}.json");
    let temp = format!("{path}.new");
    run(command(&ac()?)
        .arg(name)
        .args(args)
        .stdout(fs::File::create(&temp)?))?;
    fs::rename(temp, path)?;
    npm("web", &["run", action])
}

pub fn company() -> Result {
    let source =
        env::var("COMPANY_SOURCE").unwrap_or_else(|_| "docs/Company Vocabulary.yaml".into());
    view("company", "build", &["describe", "--json", &source])
}

pub fn journal(store: &str, task: &[&str]) -> Result {
    view("journal", "journal", &[&["show", store][..], task].concat())
}

pub fn workspace() -> Result {
    npm("web", &["run", "workspace"])
}

pub fn checks() -> Result {
    super::phase("Web builds", || {
        company()?;
        workspace()
    })?;
    super::phase("Web lint and check", || {
        npm("web", &["run", "lint"])?;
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
    let mut cmd = suite("node_modules/.bin/playwright", hosted)?;
    cmd.current_dir("web").arg("test");
    if !matches!(scope.as_str(), "all" | "") {
        eprintln!("Playwright scope: {scope}");
        // Playwright interprets each file filter as a regular expression.
        cmd.args(
            scope
                .split(' ')
                .map(|p| format!("{}$", p.replace('.', r"\."))),
        );
    }
    if !hosted {
        cmd.arg(format!("--workers={}", super::generated::browser_workers()))
            .arg("--output=../target/web-test-results/playwright");
    }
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
