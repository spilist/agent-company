use super::{Path, Result, command, env, fs, output, prepare, run};
use rustix::fs::{Access, AtFlags, CWD, accessat};
use sha2::{Digest, Sha256};
use std::{io::Write, os::unix::fs::PermissionsExt, time::Duration};
use tempfile::NamedTempFile;

pub const AWIKI: &str = "0.8.0";
pub const SHEAR: &str = "1.14.1";
pub const DENY: &str = "0.22.3";
pub const ELAN: &str = "4.5.0";
pub const TLC: &str = "1.7.4";
pub const JAR: &str = ".tools/lib/tla2tools.jar";
const PNPM_SHA: &str = "6c1c71d00f82765d8f7488df6d1a94533fd1ad5d47c86da41211b1da1093c9d4";
const TLC_SHA: &str = "936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88";
const STRACE: &str = "7.4";
const STRACE_SHA: &str = "0f25f761009ddf1da342570ee30ebcda48306a30a88c3689aa99f7ee8f4ec2b4";
fn digest(name: &str, target: &str) -> Result<&'static str> {
    Ok(match (name, target) {
        ("AWIKI", "x86_64-unknown-linux-gnu") => {
            "be4ca7a9ae4a2d5db721c8be01f388d0f7a667c593ff26c6a7dae025deb542e5"
        }
        ("AWIKI", "aarch64-unknown-linux-gnu") => {
            "d47d6513f6f67312452d89e4d9d11d334d1453e0b24202141ff7790fa4675222"
        }
        ("AWIKI", "x86_64-apple-darwin") => {
            "cb356d88955b131f11a8912a9ce105b569f2660acb17c7e34ab8c9ac0ba0391c"
        }
        ("AWIKI", "aarch64-apple-darwin") => {
            "287b292d12db0cbd11b50f25f7e38459cfb401fe0dd1708f1b29c67b1ded6cb5"
        }
        ("SHEAR", "x86_64-unknown-linux-musl") => {
            "7b4cec5ec12e22717670721ace1edbd97a65cb9e08864466d292a3009bb85d1a"
        }
        ("SHEAR", "aarch64-unknown-linux-musl") => {
            "7b8c61cca4f2628cbc847ba4dfda37924b8dd2dba8ba19fe4107797f87e6b3ea"
        }
        ("SHEAR", "x86_64-apple-darwin") => {
            "c414e63bdc08205c19b276456fc8ac5af6e33c3f2b40086a782fedb7c13e5567"
        }
        ("SHEAR", "aarch64-apple-darwin") => {
            "925a8e005a4966ce1e3f63d70743dbc68dd16e3369eea9aa91cfcb3ba61727cf"
        }
        ("ELAN", "x86_64-unknown-linux-gnu") => {
            "797beeb1244d07a6887942f85b32b5c03339c5a69adbb24ffa6ca747eb6bd5e4"
        }
        ("ELAN", "aarch64-unknown-linux-gnu") => {
            "bcbd317af7c5b6a14c55cbaa601045f4bd2513ec36ae38cc0764bd894e270695"
        }
        ("ELAN", "x86_64-apple-darwin") => {
            "bc2d0b6e303237480fe03080469f758748775a3f84d84c979e6ecce0517f425e"
        }
        ("ELAN", "aarch64-apple-darwin") => {
            "168e74a381e01c4d6d322f04dc72ab08fec416cbfb3aaa7805f209231f61acf6"
        }
        ("DENY", "x86_64-unknown-linux-musl") => {
            "f035cdae94653ba549241b4ef9e442b35649e9f7f5c1ee462381571763a9ff8c"
        }
        ("DENY", "aarch64-unknown-linux-musl") => {
            "7058ed596d0c395c793f8b9da2a5f9c1701bcf80988bead0e3774b30fc15b68d"
        }
        ("DENY", "aarch64-apple-darwin") => {
            "be9bf38764d7b87998a27cd1897e507161bd6ac18fca12609cb292b6853ba4c9"
        }
        _ => return Err(format!("No qualified {name} archive for {target}").into()),
    })
}

fn fetch(url: &str) -> Result<Vec<u8>> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .new_agent();
    for attempt in 0.. {
        let result = agent.get(url).call().and_then(|mut r| {
            r.body_mut()
                .with_config()
                .limit(128 * 1024 * 1024)
                .read_to_vec()
        });
        match result {
            Ok(bytes) => return Ok(bytes),
            Err(e) if attempt >= 2 => return Err(format!("{url}: {e}").into()),
            Err(_) => std::thread::sleep(Duration::from_secs(1 << attempt)),
        }
    }
    unreachable!()
}

fn matches(bytes: &[u8], expected: &str) -> bool {
    format!("{:x}", Sha256::digest(bytes)) == expected
}

fn install(path: &str, url: &str, expected: &str, member: Option<&str>) -> Result {
    let dir = Path::new(path).parent().unwrap();
    prepare::own_tools()?;
    if dir.is_symlink() {
        return Err(
            format!("Refusing to change shared {path}. Use a private tool installation.").into(),
        );
    }
    fs::create_dir_all(dir)?;
    eprintln!("Installing {path}");
    let bytes = fetch(url)?;
    if !matches(&bytes, expected) {
        return Err(format!("SHA-256 mismatch for {path}").into());
    }
    let mut binary = NamedTempFile::new_in(dir)?;
    if let Some(member) = member {
        let mut archive = NamedTempFile::new_in(dir)?;
        archive.write_all(&bytes)?;
        run(command("tar")
            .arg("-xOf")
            .arg(archive.path())
            .arg(member)
            .stdout(binary.reopen()?))?;
        binary
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o755))?;
    } else {
        binary.write_all(&bytes)?;
    }
    binary.persist(path)?;
    Ok(())
}

pub fn ci_pnpm() -> Result {
    let (_, version) = include_str!("../../package.json")
        .split_once("pnpm@")
        .ok_or("Missing pnpm pin")?;
    let version = version.split('"').next().unwrap_or_default();
    let name = "exe.linux-x64";
    install(
        ".tools/bin/pnpm",
        &format!("https://registry.npmjs.org/@pnpm/{name}/-/{name}-{version}.tgz"),
        PNPM_SHA,
        Some("package/pnpm"),
    )
}

pub fn tlc() -> Result {
    if fs::read(JAR).is_ok_and(|bytes| matches(&bytes, TLC_SHA)) {
        return Ok(());
    }
    install(
        JAR,
        &format!("https://github.com/tlaplus/tlaplus/releases/download/v{TLC}/tla2tools.jar"),
        TLC_SHA,
        None,
    )
}

pub fn strace() -> Result {
    let (path, receipt) = (".tools/bin/strace", ".tools/bin/strace.sha256");
    if Path::new(path).is_file() && fs::read_to_string(receipt).is_ok_and(|r| r == STRACE_SHA) {
        return Ok(());
    }
    let archive = format!("{path}.tar.xz");
    install(
        &archive,
        &format!(
            "https://github.com/strace/strace/releases/download/v{STRACE}/strace-{STRACE}.tar.xz"
        ),
        STRACE_SHA,
        None,
    )?;
    let dir = tempfile::tempdir_in(".tools")?;
    run(command("tar")
        .args(["--strip-components=1", "-xJf", &archive, "-C"])
        .arg(dir.path()))?;
    run(command(
        dir.path()
            .join("configure")
            .to_str()
            .ok_or("Invalid checkout path")?,
    )
    .args(["-q", "--disable-mpers"])
    .current_dir(&dir))?;
    run(command("make").args(["-s", "-j4"]).current_dir(&dir))?;
    fs::rename(dir.path().join("src/strace"), path)?;
    fs::remove_file(archive)?;
    fs::write(receipt, STRACE_SHA)?;
    Ok(())
}

// A machine pin is independent of the executable and of archive receipts.
pub fn nose() -> Result<String> {
    let home = env::home_dir().ok_or("Missing home directory for Nose")?;
    let pin = home.join(".config/agent-company/nose.sha256");
    match pin.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err("Approved private Nose and independently approved machine pin are required; prepare them on this machine before running local verification or installation.".into());
        }
        result => result?,
    };
    let path = home.join(".cargo/bin/nose");
    let hash = fs::read_to_string(&pin)?;
    if !path.is_file() || accessat(CWD, &path, Access::EXEC_OK, AtFlags::EACCESS).is_err() {
        return Err("Approved private Nose executable is missing or not executable; prepare it on this machine.".into());
    }
    let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !matches(&bytes, hash.trim()) {
        return Err("Nose does not match the independently approved machine pin; prepare the approved private build and pin.".into());
    }
    path.into_os_string()
        .into_string()
        .map_err(|_| "Invalid Nose path".into())
}

pub fn check_nose(hosted: bool) -> Result {
    if hosted {
        println!(
            "Nose duplication check: approved private build unavailable on hosted runner; local gate covers it."
        );
        Ok(())
    } else {
        run(command(&nose()?).args(["query", "crates", "all"]))
    }
}

fn tool(name: &str, program: &str, version: &str, expected: &str) -> Result {
    let os = match env::consts::OS {
        "linux" => "unknown-linux-gnu",
        "macos" => "apple-darwin",
        _ => return Err("Only Linux and macOS have qualified archives".into()),
    };
    let mut target = format!("{}-{os}", env::consts::ARCH);
    let path = format!(".tools/bin/{program}");
    if matches!(name, "SHEAR" | "DENY") {
        target = target.replace("linux-gnu", "linux-musl");
    }
    if Path::new(".tools/bin").is_symlink() {
        return Err("Cannot bootstrap into shared tools".into());
    }
    if name == "DENY" && target == "x86_64-apple-darwin" {
        if !version_ok(&path, expected) {
            super::cargo(&[
                "install",
                "--locked",
                "--version",
                &format!("={version}"),
                "--root",
                ".tools",
                program,
            ])?;
        }
        return Ok(());
    }
    let hash = digest(name, &target)?;
    let receipt = format!("{path}.sha256");
    if fs::read_to_string(&receipt).as_deref().ok() == Some(hash)
        && Path::new(&path).is_file()
        && (name == "ELAN" || version_ok(&path, expected))
    {
        return Ok(());
    }
    let (repo, archive, member) = match name {
        "AWIKI" => (
            "corca-ai/awiki",
            format!("awiki-{target}.tar.xz"),
            format!("awiki-{target}/awiki"),
        ),
        "SHEAR" => (
            "Boshen/cargo-shear",
            format!("cargo-shear-{target}.tar.gz"),
            program.into(),
        ),
        "DENY" => (
            "EmbarkStudios/cargo-deny",
            format!("cargo-deny-{version}-{target}.tar.gz"),
            format!("cargo-deny-{version}-{target}/cargo-deny"),
        ),
        "ELAN" => (
            "leanprover/elan",
            format!("elan-{target}.tar.gz"),
            program.into(),
        ),
        _ => unreachable!(),
    };
    let tag = if name == "DENY" { "" } else { "v" };
    install(
        &path,
        &format!("https://github.com/{repo}/releases/download/{tag}{version}/{archive}"),
        hash,
        Some(&member),
    )?;
    fs::write(receipt, hash)?;
    Ok(())
}

fn version_ok(program: &str, expected: &str) -> bool {
    output(command(program).arg("--version")).is_ok_and(|v| v == expected)
}

fn versions() -> Result<Vec<(&'static str, &'static str, &'static str, String)>> {
    let tools = vec![
        ("AWIKI", "awiki", AWIKI, AWIKI.to_owned()),
        ("SHEAR", "cargo-shear", SHEAR, format!("Version: {SHEAR}")),
        ("DENY", "cargo-deny", DENY, format!("cargo-deny {DENY}")),
    ];
    Ok(tools)
}

pub fn lean() -> Result {
    prepare::own_tools()?;
    if !output(command("elan").arg("--version"))
        .is_ok_and(|v| v.starts_with(&format!("elan {ELAN} ")))
    {
        tool("ELAN", "elan-init", ELAN, "")?;
        run(command(".tools/bin/elan-init").args([
            "-y",
            "--default-toolchain",
            "none",
            "--no-modify-path",
        ]))?;
    }
    run(command("elan").args([
        "toolchain",
        "install",
        include_str!("../../lean-toolchain").trim(),
    ]))
}

pub fn bootstrap() -> Result {
    nose()?;
    prepare::own_tools()?;
    run(command("rustup").args(["toolchain", "install", "--no-self-update"]))?;
    archives()?;
    lean()?;
    doctor()
}

pub fn archives() -> Result {
    nose()?;
    docs_tools()?;
    tool("ELAN", "elan-init", ELAN, "")?;
    if cfg!(target_os = "linux") {
        strace()?;
    }
    tlc()
}

fn docs_tools() -> Result {
    prepare::own_tools()?;
    for (key, program, version, expected) in versions()? {
        tool(key, program, version, &expected)?;
    }
    Ok(())
}

pub fn ci_docs() -> Result {
    docs_tools()?;
    doctor_docs()
}

pub fn docs_versions() -> Result {
    nose()?;
    doctor_docs()
}

fn doctor_docs() -> Result {
    for (_, program, _, expected) in versions()? {
        if !version_ok(program, &expected) {
            return Err(
                format!("{program} must report {expected}. Run cargo xtask bootstrap.").into(),
            );
        }
    }
    let rust = include_str!("../../rust-toolchain.toml")
        .lines()
        .find_map(|l| l.strip_prefix("channel = "))
        .ok_or("Missing Rust pin")?
        .trim_matches('"');
    print_version("rustc", &format!("rustc {rust} "))?;
    if !version_ok(
        "node",
        &format!("v{}", include_str!("../../.node-version").trim()),
    ) {
        return Err("Install the Node version in .node-version".into());
    }
    Ok(())
}

fn print_version(program: &str, prefix: &str) -> Result {
    let found = output(command(program).arg("--version"))?;
    if !found.starts_with(prefix) {
        return Err(format!("Unexpected {found}, expected {prefix}").into());
    }
    println!("{found}");
    Ok(())
}

pub fn doctor() -> Result {
    nose()?;
    prepare::own_tools()?;
    run(command("java").arg("-version"))?;
    doctor_docs()?;
    let lean = include_str!("../../lean-toolchain")
        .trim()
        .split_once(":v")
        .ok_or("Missing Lean pin")?
        .1;
    print_version("lean", &format!("Lean (version {lean},"))
}
