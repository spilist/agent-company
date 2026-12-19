//! Dependency preparation before ac and its formal tools have been built.
use std::{
    env, fs, io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

use crate::{Result, git, together, web::npm};

fn run(program: &str, args: &[&str]) -> Result {
    crate::run(crate::command(program).args(args))
}

pub fn own_tools() -> Result {
    if Path::new(".tools").is_symlink() {
        return Err(
            "A linked .tools would replace another checkout's hook. Run cargo xtask tools-share."
                .into(),
        );
    }
    Ok(())
}

pub fn tools_share() -> Result {
    let root = primary()?;
    if env::current_dir()? == root {
        return Err("This is the main checkout. Run cargo xtask bootstrap.".into());
    }
    let primary = root.join(".tools");
    let local = Path::new(".tools");
    if local.is_symlink() {
        fs::remove_file(local)?;
    }
    fs::create_dir_all(local)?;

    for dir in ["bin", "lib"] {
        let link = local.join(dir);
        if link.exists() && !link.is_symlink() {
            continue;
        }
        let source = primary.join(dir);
        if !source.is_dir() {
            return Err("Run cargo xtask bootstrap in the primary checkout first.".into());
        }
        if link.read_link().is_ok_and(|target| target == source) {
            continue;
        }
        if link.is_symlink() {
            fs::remove_file(&link)?;
        }
        symlink(source, link)?;
    }
    Ok(())
}

const WEB_INPUTS: [(&str, &str); 2] = [
    ("package-lock.json", ".ac-lock"),
    ("package.json", ".ac-manifest"),
];

fn web_inputs() -> io::Result<Vec<(&'static str, Vec<u8>)>> {
    WEB_INPUTS
        .into_iter()
        .map(|(input, receipt)| Ok((receipt, fs::read(Path::new("web").join(input))?)))
        .collect()
}

pub fn web() -> Result {
    let inputs = web_inputs()?;
    npm("web", &["ci", "--ignore-scripts"])?;
    if web_inputs()? != inputs {
        return Err("Web package inputs changed during installation; rerun web-bootstrap".into());
    }
    for (receipt, bytes) in inputs {
        fs::write(Path::new("web/node_modules").join(receipt), bytes)?;
    }
    Ok(())
}

fn primary() -> Result<PathBuf> {
    Ok(Path::new(&git(&[
        "rev-parse",
        "--path-format=absolute",
        "--git-common-dir",
    ])?)
    .parent()
    .ok_or("Missing Git directory")?
    .to_owned())
}

pub fn share() -> Result {
    if Path::new("web").is_symlink() {
        return Err("Use this checkout’s own web directory.".into());
    }
    let primary = primary()?.join("web");
    if primary.canonicalize()? == Path::new("web").canonicalize()? {
        return Err("This is the main checkout. Run cargo xtask web-bootstrap.".into());
    }
    let local = Path::new("web/node_modules");
    if local.is_symlink() {
        fs::remove_file(local)?;
    }
    let installed = primary.join("node_modules");
    let inputs = web_inputs()?;
    let matches = |dir: &Path| {
        inputs.iter().all(|(receipt, expected)| {
            fs::read(dir.join(receipt)).is_ok_and(|bytes| bytes == *expected)
        })
    };
    let bin = local.join(".bin");
    if bin.is_dir() && !bin.is_symlink() {
        return if matches(local) { Ok(()) } else { web() };
    }
    if !installed.join(".bin").is_dir() || !matches(&installed) {
        return web();
    }
    fs::create_dir_all(local)?;
    for entry in fs::read_dir(installed)? {
        let entry = entry?;
        let name = entry.file_name();
        let text = name.to_string_lossy();
        if (text.starts_with('.') && text != ".bin") || matches!(&*text, "$app" | "node_modules") {
            continue;
        }
        let link = local.join(name);
        if link.is_symlink() {
            fs::remove_file(&link)?;
        }
        symlink(entry.path(), link)?;
    }
    Ok(())
}

fn clean(revision: &str) -> Result {
    if git(&["rev-parse", "HEAD"])? != revision || !git(&["status", "--porcelain"])?.is_empty() {
        return Err("Upgrade needs a clean checkout at the requested revision".into());
    }
    Ok(())
}

const STAGE: &str = ".tools/upgrade-stage";
const WEB: &str = ".tools/upgrade-stage/web";

fn install(store: &Path, revision: &str) -> Result {
    run(
        "git",
        &[
            "archive",
            "--output=.tools/upgrade-stage/source.tar",
            revision,
            "web",
            "vendor/overlord/web",
        ],
    )?;
    run(
        "tar",
        &["-xf", ".tools/upgrade-stage/source.tar", "-C", STAGE],
    )?;
    run("cargo", &["xtask", "bootstrap-tools"])?;
    together(
        || npm(WEB, &["ci", "--ignore-scripts"]),
        || run("cargo", &["xtask", "formal"]),
    )?;
    run("cargo", &["xtask", "context-hook-build"])?;
    together(
        || run("cargo", &["build", "--release", "--locked", "-p", "ac-cli"]),
        || npm(WEB, &["run", "workspace"]),
    )?;
    clean(revision)?;
    let settings = location("AC_SETTINGS", ".config/agent-company/workspace.env")?;
    run(
        "target/release/ac",
        &[
            "workspace",
            "upgrade",
            store.to_str().ok_or("Invalid store path")?,
            settings.to_str().ok_or("Invalid settings path")?,
            ".tools/upgrade-stage/web/dist/workspace",
            revision,
        ],
    )?;
    if fs::read_to_string(store.join("runtime/current/revision"))?.trim_end() != revision {
        return Err("Installed revision differs from the upgrade target".into());
    }
    Ok(())
}

fn location(name: &str, default: &str) -> Result<PathBuf> {
    match env::var_os(name).filter(|s| !s.is_empty()) {
        Some(path) => Ok(path.into()),
        None => Ok(PathBuf::from(env::var_os("HOME").ok_or("Missing HOME")?).join(default)),
    }
}

pub fn upgrade() -> Result {
    let Ok(target) = env::var("AC_INSTALL_REVISION") else {
        return run("./install.sh", &[]);
    };
    let store = location("AC_STORE", ".local/share/agent-company")?;
    let pending = store.join("runtime/upgrade-pending");
    let marker = fs::read_to_string(&pending)?;
    let (_, revision) = marker
        .trim_end()
        .split_once(' ')
        .ok_or("Missing upgrade revision")?;
    if target != revision
        || env::var_os("AC_UPGRADE_REVISION").is_some_and(|r| !r.is_empty() && r != revision)
    {
        return Err("Requested upgrade revision differs from checkout".into());
    }
    clean(revision)?;
    if [".tools", ".tools/bin", ".tools/lib"]
        .iter()
        .any(|path| Path::new(path).is_symlink())
    {
        return Err("Upgrade needs a private .tools directory".into());
    }
    match fs::remove_dir_all(STAGE) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
        _ => (),
    }
    fs::create_dir_all(STAGE)?;
    let installed = install(&store, revision);
    let cleanup = fs::remove_dir_all(STAGE);
    installed?;
    cleanup?;
    fs::remove_file(pending)?;
    println!("Installed {revision}");
    Ok(())
}
