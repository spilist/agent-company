//! Build the dashboard before Rust embeds it. Service control stays with the operator.
use super::{Result, command, run, rust_tests, web::npm};
use std::{
    env, fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const SOURCE: &str = "vendor/overlord";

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

pub fn dashboard() -> Result {
    npm(
        SOURCE,
        &["ci", "--ignore-scripts", "--no-audit", "--no-fund"],
    )?;
    npm(SOURCE, &["run", "build"])
}

pub fn build() -> Result {
    dashboard()?;
    run(command("cargo").current_dir(SOURCE).args([
        "build",
        "--release",
        "--locked",
        "--target-dir",
        "target",
    ]))
}

pub fn stage(prefix: Option<&str>) -> Result {
    let prefix = prefix
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("PREFIX")
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
        })
        .or_else(|| env::home_dir().map(|p| p.join(".local")))
        .ok_or("set PREFIX or HOME")?;
    build()?;
    Ok(install(
        &Path::new(SOURCE).join("target/release/overlord"),
        &prefix,
    )?)
}

pub fn observers(hosted: bool) -> Result {
    dashboard()?;
    let manifest = ["--manifest-path", "vendor/overlord/Cargo.toml"];
    let home = "/tmp/home";
    super::test_with_runner(
        &manifest,
        hosted,
        &[
            "env",
            &format!("TMPDIR={home}"),
            &format!("OVERLORD_CONFIG_DIR={home}/fixture"),
        ],
    )?;
    run(command("cargo").args(["build", "--locked"]).args(manifest))?;
    rust_tests(
        &[
            "--test",
            "workspace-command",
            "seat_tick_test::go_profiles",
            "--",
            "--ignored",
        ],
        hosted,
    )
}
