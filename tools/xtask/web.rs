use super::{Result, ac, cargo, command, env, fs, pins::NPM, prepare, run, suite};
use std::path::Path;

fn own() -> Result {
    if Path::new("web/node_modules").is_symlink() {
        return Err("web/node_modules is shared. Run cargo xtask web-share.".into());
    }
    Ok(())
}

pub fn npm(dir: &str, args: &[&str]) -> Result {
    if dir == "web" {
        own()?;
    }
    run(command("npm")
        .args([
            "exec",
            "--yes",
            &format!("--package=npm@{NPM}"),
            "--",
            "npm",
            "--prefix",
            dir,
        ])
        .args(args))
}

pub fn browser(args: &[&str]) -> Result {
    own()?;
    run(command("npm")
        .current_dir("web")
        .args([
            "exec",
            "--yes",
            &format!("--package=npm@{NPM}"),
            "--",
            "npm",
            "exec",
            "--",
            "playwright",
        ])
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
    // CI plans the scope once from the pull request's paths; a local run derives it with the same rule.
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
    if scope != "all" {
        eprintln!("Playwright scope: {scope}");
        cmd.args(scope.split(' '));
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
    for args in [
        &["install", "webkit"][..],
        &[
            "test",
            "--browser=webkit",
            "--workers=2",
            r"phone-.*\.spec\.ts",
        ],
    ] {
        run(command("node_modules/.bin/playwright")
            .current_dir("web")
            .args(args))?;
    }
    Ok(())
}
