//! Build the dashboard before Rust embeds it. Service control stays with the operator.
use std::{
    env, fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

const SOURCE: &str = "vendor/overlord";

fn run(tool: &str, args: &[&str]) -> io::Result<()> {
    let status = Command::new(tool).current_dir(SOURCE).args(args).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{tool} failed with {status}")))
    }
}

fn install(release: &Path, prefix: &Path) -> io::Result<()> {
    let bin = prefix.join("bin");
    fs::create_dir_all(&bin)?;
    let mut staged = tempfile::NamedTempFile::new_in(&bin)?;
    io::copy(&mut fs::File::open(release)?, &mut staged)?;
    staged
        .as_file()
        .set_permissions(fs::Permissions::from_mode(0o755))?;
    staged.as_file().sync_all()?;
    let dest = bin.join("overlord");
    staged.persist(&dest)?;
    println!("Installed {}", dest.display());
    Ok(())
}

fn main() -> io::Result<()> {
    let mut args = env::args().skip(1);
    let action = args.next().unwrap_or_default();
    let Some(version) = args.next() else {
        return Err(io::Error::other("missing npm version"));
    };
    if !matches!(
        action.as_str(),
        "overlord-web" | "overlord-build" | "install-overlord"
    ) {
        return Err(io::Error::other("unknown build target"));
    }
    let package = format!("--package=npm@{version}");
    let npm = |args: &[&str]| {
        let mut command = vec!["exec", "--yes", &package, "--", "npm"];
        command.extend_from_slice(args);
        run("npm", &command)
    };
    npm(&["ci", "--ignore-scripts", "--no-audit", "--no-fund"])?;
    npm(&["run", "build"])?;
    if action != "overlord-web" {
        run(
            "cargo",
            &["build", "--release", "--locked", "--target-dir", "target"],
        )?;
    }
    if action == "install-overlord" {
        let prefix = env::var_os("PREFIX")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::home_dir().map(|p| p.join(".local")))
            .ok_or_else(|| io::Error::other("set PREFIX or HOME"))?;
        install(&Path::new(SOURCE).join("target/release/overlord"), &prefix)?;
    }
    Ok(())
}
