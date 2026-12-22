//! Build the dashboard before Rust embeds it. Service control stays with the operator.
use super::{Result, command, generated::dashboard_fits, run, web::npm};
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
    let dir = env::current_dir()?.join(SOURCE);
    for (tool, args) in [
        (
            "svelte-check",
            &["--tsconfig", "./tsconfig.json", "--fail-on-warnings"][..],
        ),
        ("tsrs", &["--noEmit"][..]),
        ("vite", &["build"][..]),
    ] {
        let bin = dir.join("node_modules/.bin").join(tool);
        run(command(bin.to_str().ok_or("Invalid dashboard path")?)
            .current_dir(&dir)
            .args(args))?;
    }
    check_bundle(&dir.join("web/dist/assets"))
}

pub fn check_bundle(assets: &Path) -> Result {
    let mut files = Vec::new();
    for entry in fs::read_dir(assets)? {
        let path = entry?.path();
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("index-") && n.ends_with(".js"))
        {
            files.push(path);
        }
    }
    if files.is_empty() {
        return Err("Missing dashboard index bundle".into());
    }
    let output = command("gzip").arg("-c").args(files).output()?;
    if !output.status.success() {
        return Err("Could not compress dashboard index bundle".into());
    }
    let bytes = output.stdout.len() as u64;
    eprintln!("Dashboard index bundle: {bytes} gzip bytes");
    if !dashboard_fits(bytes) {
        return Err("Dashboard index bundle outside size budget".into());
    }
    Ok(())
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

pub fn prepare(hosted: bool) -> Result {
    dashboard()?;
    let manifest = ["--manifest-path", "vendor/overlord/Cargo.toml"];
    let temp;
    let home = if cfg!(target_os = "linux") {
        temp = None;
        PathBuf::from("/tmp/home")
    } else {
        let dir = tempfile::tempdir()?;
        let path = dir.path().to_path_buf();
        temp = Some(dir);
        path
    };
    let mut tests = super::test_command(
        hosted,
        &[
            "env",
            &format!("TMPDIR={}", home.display()),
            &format!("OVERLORD_CONFIG_DIR={}/fixture", home.display()),
        ],
    )?;
    run(tests.args(manifest))?;
    drop(temp);
    run(command("cargo").args(["build", "--locked"]).args(manifest))
}

pub fn observers(hosted: bool) -> Result {
    observe(super::workspace_tests(hosted, &[])?)
}

pub fn observer_check() -> Result {
    prepare(false)?;
    observe(super::rust_suite(false, &[])?)
}

fn observe(cmd: std::process::Command) -> Result {
    let done = observer_command(cmd).output()?;
    let text = [done.stdout, b"\n".to_vec(), done.stderr].concat();
    let text = String::from_utf8_lossy(&text);
    eprintln!("{text}");
    if !done.status.success() {
        return Err(format!("The native worker observers failed with {}", done.status).into());
    }
    observed(&text)
}

fn observed(text: &str) -> Result {
    match super::suites::finished(text) {
        Some((1.., _)) => Ok(()),
        _ => Err("No native worker observer ran".into()),
    }
}

pub(super) fn cases() -> Result {
    let ran = |passed: usize| {
        observed(&format!(
            "running {passed} tests\n\ntest result: ok. {passed} passed; 0 failed; 0 ignored; 0 measured; 659 filtered out; finished in 1.00s\n"
        ))
    };
    assert!(ran(3).is_ok());
    assert!(ran(0).is_err() && observed("").is_err());
    Ok(())
}

fn observer_command(mut cmd: std::process::Command) -> std::process::Command {
    cmd.args([
        "--test",
        "workspace-command",
        "seat_tick_test::go_profiles",
        "--",
        "--ignored",
    ]);
    cmd
}
