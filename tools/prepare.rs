//! Dependency preparation before ac and its formal tools have been built.
use std::{
    env, fs, io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::Command,
};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn run(program: &str, args: &[&str]) -> Result {
    let status = Command::new(program).args(args).status()?;
    if !status.success() {
        return Err(format!("{program} {} failed with {status}", args.join(" ")).into());
    }
    Ok(())
}

fn git(args: &[&str]) -> Result<String> {
    let output = Command::new("git").args(args).output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    Ok(String::from_utf8(output.stdout)?.trim_end().to_owned())
}

fn npm(version: &str, web: &str, args: &[&str]) -> Result {
    let pin = format!("--package=npm@{version}");
    let mut command = vec!["exec", "--yes", &pin, "--", "npm", "--prefix", web];
    command.extend(args);
    run("npm", &command)
}

fn share(make: &str) -> Result {
    let primary = Path::new(&git(&[
        "rev-parse",
        "--path-format=absolute",
        "--git-common-dir",
    ])?)
    .parent()
    .ok_or("Missing Git directory")?
    .join("web");
    if primary.canonicalize()? == Path::new("web").canonicalize()? {
        return Err("This is the main checkout. Run make web-bootstrap.".into());
    }
    let local = Path::new("web/node_modules");
    if local.is_symlink() {
        fs::remove_file(local)?;
    }
    let installed = primary.join("node_modules");
    let lock = fs::read("web/package-lock.json")?;
    let matches = |dir: &Path| fs::read(dir.join(".ac-lock")).is_ok_and(|bytes| bytes == lock);
    let bin = local.join(".bin");
    if bin.is_dir() && !bin.is_symlink() {
        return if matches(local) {
            Ok(())
        } else {
            run(make, &["web-bootstrap"])
        };
    }
    if !installed.join(".bin").is_dir() || !matches(&installed) {
        return run(make, &["web-bootstrap"]);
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

fn install(make: &str, version: &str, store: &Path, revision: &str) -> Result {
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
    let pins = fs::read("tools.mk")?;
    let previous = ".tools/upgrade-tools.mk";
    if fs::read(previous).is_ok_and(|bytes| bytes == pins) && run(make, &["doctor"]).is_ok() {
        run(make, &["bootstrap-tools"])?;
    } else {
        run(make, &["-B", "bootstrap-tools"])?;
        fs::write(previous, pins)?;
    }
    npm(version, WEB, &["ci", "--ignore-scripts"])?;
    run(make, &["formal"])?;
    run(make, &["context-hook-build"])?;
    run("cargo", &["build", "--release", "--locked", "-p", "ac-cli"])?;
    npm(version, WEB, &["run", "workspace"])?;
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

fn upgrade(make: &str, version: &str) -> Result {
    let store = location("AC_STORE", ".local/share/agent-company")?;
    let pending = store.join("runtime/upgrade-pending");
    let marker = fs::read_to_string(&pending)?;
    let (_, revision) = marker
        .trim_end()
        .split_once(' ')
        .ok_or("Missing upgrade revision")?;
    if env::var_os("AC_UPGRADE_REVISION").is_some_and(|r| !r.is_empty() && r != revision) {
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
    let installed = install(make, version, &store, revision);
    let cleanup = fs::remove_dir_all(STAGE);
    installed?;
    cleanup?;
    fs::remove_file(pending)?;
    println!("Installed {revision}");
    Ok(())
}

fn main() -> Result {
    let args: Vec<_> = env::args().collect();
    let [_, action, make, version] = &args[..] else {
        return Err("Expected action, Make command and npm version".into());
    };
    match action.as_str() {
        "upgrade" => upgrade(make, version),
        "web-share" => share(make),
        "web-bootstrap" => {
            npm(version, "web", &["ci", "--ignore-scripts"])?;
            fs::copy("web/package-lock.json", "web/node_modules/.ac-lock")?;
            Ok(())
        }
        _ => Err("Unknown preparation action".into()),
    }
}
