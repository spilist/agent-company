#![allow(dead_code)]
use super::{EnvironmentFields, clean, token_from_output};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Clone)]
pub(crate) struct Observed {
    pub(crate) os: String,
    pub(crate) arch: String,
    pub(crate) raw: Vec<(&'static str, String)>,
    pub(crate) playwright_raw: String,
    pub(crate) browser: Option<String>,
    pub(crate) tlc: String,
    pub(crate) nose: String,
    pub(crate) env_digest: String,
}

/// Where tools are looked up. Rustup puts its Cargo bin directory on `PATH` only for the producer
/// it starts, so that directory is the last resort here: a tool `PATH` already resolves is found
/// where verification ran it, and a standalone CLI still finds the ones rustup supplied.
pub(super) fn observation_paths(
    root: &Path,
    home: Option<PathBuf>,
    cargo_home: Option<PathBuf>,
    path: std::ffi::OsString,
) -> Vec<PathBuf> {
    let mut paths = vec![root.join(".tools/bin")];
    if let Some(home) = &home {
        paths.push(home.join(".elan/bin"));
    }
    paths.extend(env::split_paths(&path));
    if let Some(cargo) = cargo_home
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| home.map(|home| home.join(".cargo")))
    {
        paths.push(cargo.join("bin"));
    }
    paths
}

fn verify_command(root: &Path, program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.current_dir(root).args(args);
    let paths = observation_paths(
        root,
        env::var_os("HOME").map(PathBuf::from),
        env::var_os("CARGO_HOME").map(PathBuf::from),
        env::var_os("PATH").unwrap_or_default(),
    );
    cmd.env("PATH", env::join_paths(paths).ok()?);
    for (key, _) in env::vars_os() {
        if key == "CARGO_MANIFEST_DIR"
            || key == "CARGO_MANIFEST_PATH"
            || key.as_encoded_bytes().starts_with(b"CARGO_PKG_")
        {
            cmd.env_remove(key);
        }
    }
    let out = cmd.output().ok()?;
    out.status.success().then(|| {
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn tool_version(root: &Path, program: &str, args: &[&str]) -> String {
    verify_command(root, program, args).unwrap_or_else(|| "missing".into())
}

fn relevant_env_digest() -> String {
    env_digest(
        env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))),
    )
}

/// Digest of the variables that can change a verification result. It leaves out what rustup and
/// Cargo always add for their children (`RUSTUP_TOOLCHAIN`, `CARGO`, `CARGO_HOME`,
/// `CARGO_MANIFEST_*`, `CARGO_PKG_*`), so the producer under `cargo xtask` and a standalone CLI
/// agree; the toolchain actually used is recorded by the `rustc` and `cargo` fields and compared
/// with the tree pin.
pub(super) fn env_digest(variables: impl Iterator<Item = (String, String)>) -> String {
    let mut variables: Vec<(String, String)> = variables
        .filter(|(k, _)| {
            matches!(
                k.as_str(),
                "RUSTFLAGS"
                    | "CARGO_ENCODED_RUSTFLAGS"
                    | "RUSTC"
                    | "RUSTC_WRAPPER"
                    | "NODE_OPTIONS"
                    | "NODE_ENV"
                    | "COMPANY_SOURCE"
                    | "AC_PLAYWRIGHT"
                    | "RUST_TEST_THREADS"
                    | "CI"
                    | "GITHUB_ACTIONS"
                    | "TZ"
                    | "LANG"
                    | "LC_ALL"
            ) || (k.starts_with("CARGO_")
                && k != "CARGO_HOME"
                && !k.ends_with("_DIR")
                && !k.starts_with("CARGO_MANIFEST_")
                && !k.starts_with("CARGO_PKG_"))
        })
        .collect();
    variables.sort();
    let mut hash = Sha256::new();
    for (k, v) in variables {
        hash.update(k.as_bytes());
        hash.update([0]);
        hash.update(v.as_bytes());
        hash.update([0]);
    }
    hex(&hash.finalize()[..8])
}

fn hash_prefix(path: &Path) -> String {
    fs::read(path)
        .ok()
        .map(|bytes| hex(&Sha256::digest(bytes)[..8]))
        .unwrap_or_else(|| "missing".into())
}

pub(crate) fn shell_path(root: PathBuf, bytes: &[u8]) -> Result<PathBuf, String> {
    if !root.is_absolute() {
        return Err("ambiguous browser root".into());
    }
    let manifest: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let shell = manifest["browsers"]
        .as_array()
        .ok_or("missing browsers")?
        .iter()
        .find(|item| item["name"] == "chromium-headless-shell")
        .ok_or("missing headless shell")?;
    if !shell["revisionOverrides"].is_null() {
        return Err("platform override".into());
    }
    let revision = shell["revision"]
        .as_str()
        .ok_or("missing revision")?
        .parse::<u64>()
        .map_err(|e| e.to_string())?;
    Ok(root.join(format!("chromium_headless_shell-{revision}")))
}

fn browser_install(checkout: &Path) -> Result<PathBuf, String> {
    let root = env::var_os("PLAYWRIGHT_BROWSERS_PATH")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME").map(|home| {
                let home = PathBuf::from(home);
                if cfg!(target_os = "macos") {
                    home.join("Library/Caches/ms-playwright")
                } else {
                    home.join(".cache/ms-playwright")
                }
            })
        })
        .ok_or("missing browser root")?;
    let manifest = fs::read(checkout.join("web/node_modules/playwright-core/browsers.json"))
        .map_err(|e| e.to_string())?;
    shell_path(root, &manifest)
}

fn installed(hash: &mut Sha256, root: &Path, path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let meta = path.symlink_metadata().map_err(|e| e.to_string())?;
    let rel = path.strip_prefix(root).unwrap_or(path);
    let name = rel.as_os_str().as_encoded_bytes();
    hash.update(name.len().to_le_bytes());
    hash.update(name);
    hash.update(meta.permissions().mode().to_le_bytes());
    if meta.is_dir() {
        let mut entries = fs::read_dir(path)
            .map_err(|e| e.to_string())?
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?;
        entries.sort_by_key(|entry| entry.file_name());
        hash.update(entries.len().to_le_bytes());
        for entry in entries {
            installed(hash, root, &entry.path())?;
        }
    } else if meta.is_file() {
        hash.update(meta.len().to_le_bytes());
        let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
        let mut buffer = [0u8; 64 * 1024];
        let mut total = 0u64;
        loop {
            let read = file.read(&mut buffer).map_err(|e| e.to_string())?;
            if read == 0 {
                break;
            }
            total += read as u64;
            hash.update(&buffer[..read]);
        }
        if total != meta.len() {
            return Err("browser changed while reading".into());
        }
    } else if meta.file_type().is_symlink() {
        let target = fs::read_link(path).map_err(|e| e.to_string())?;
        let target = target.strip_prefix(root).unwrap_or(&target);
        let bytes = target.as_os_str().as_encoded_bytes();
        hash.update(bytes.len().to_le_bytes());
        hash.update(bytes);
    } else {
        return Err("unsupported browser file".into());
    }
    Ok(())
}

pub(crate) fn browser_key(path: &Path) -> Result<String, String> {
    let mut hash = Sha256::new();
    installed(&mut hash, path, path)?;
    Ok(hex(&hash.finalize()))
}

pub(crate) fn playwright_inputs(
    cli: &str,
    browser: bool,
    shell: impl FnOnce() -> Result<PathBuf, String>,
) -> Result<(String, Option<String>), String> {
    let output = Command::new(cli)
        .arg("--version")
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("missing Playwright version".into());
    }
    let version = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
    .trim()
    .to_owned();
    if version.is_empty() {
        return Err("missing Playwright version".into());
    }
    let key = browser.then(|| browser_key(&shell()?)).transpose()?;
    Ok((version, key))
}

/// The compiler Cargo runs: `RUSTC` when set, so an override is recorded and meets the tree pin.
pub(super) fn compiler(rustc: Option<std::ffi::OsString>) -> String {
    rustc
        .and_then(|value| value.into_string().ok())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "rustc".into())
}

pub(crate) fn observe(checkout: &Path) -> Observed {
    let mut raw = Vec::new();
    let rustc = compiler(env::var_os("RUSTC"));
    for (name, program, args) in [
        ("rustc", rustc.as_str(), &["--version"][..]),
        ("cargo", "cargo", &["--version"][..]),
        ("node", "node", &["--version"][..]),
        ("npm", "npm", &["--version"][..]),
        ("lake", "lake", &["--version"][..]),
        ("bwrap", "bwrap", &["--version"][..]),
        ("strace", "strace", &["-V"][..]),
        ("java", "java", &["-version"][..]),
        ("awiki", "awiki", &["--version"][..]),
        ("cargo-shear", "cargo-shear", &["--version"][..]),
        ("cargo-deny", "cargo-deny", &["--version"][..]),
        ("elan", "elan", &["--version"][..]),
    ] {
        raw.push((name, tool_version(checkout, program, args)));
    }
    let cli = checkout.join("web/node_modules/.bin/playwright");
    let playwright_raw = verify_command(checkout, cli.to_str().unwrap_or(""), &["--version"])
        .unwrap_or_else(|| "missing".into());
    let browser = browser_install(checkout)
        .ok()
        .and_then(|path| browser_key(&path).ok());
    let tlc = hash_prefix(&checkout.join(".tools/lib/tla2tools.jar"));
    let nose = env::var_os("HOME")
        .map(|home| hash_prefix(&PathBuf::from(home).join(".cargo/bin/nose")))
        .unwrap_or_else(|| "missing".into());
    Observed {
        os: env::consts::OS.to_owned(),
        arch: env::consts::ARCH.to_owned(),
        raw,
        playwright_raw,
        browser,
        tlc,
        nose,
        env_digest: relevant_env_digest(),
    }
}

impl Observed {
    fn raw_for(&self, name: &str) -> &str {
        self.raw
            .iter()
            .find(|(key, _)| *key == name)
            .map_or("missing", |(_, value)| value.as_str())
    }

    pub(crate) fn fields(&self) -> EnvironmentFields {
        let value = |name: &str, limit: usize| token_from_output(name, self.raw_for(name), limit);
        EnvironmentFields {
            os: clean(&self.os, 12),
            arch: clean(&self.arch, 12),
            rustc: value("rustc", 12),
            cargo: value("cargo", 12),
            node: value("node", 12),
            npm: value("npm", 12),
            lake: value("lake", 12),
            playwright: token_from_output("playwright", &self.playwright_raw, 12),
            awiki: value("awiki", 12),
            shear: token_from_output("shear", self.raw_for("cargo-shear"), 12),
            deny: token_from_output("deny", self.raw_for("cargo-deny"), 12),
            elan: value("elan", 12),
            tlc: self.tlc.clone(),
            nose: self.nose.clone(),
            env: self.env_digest.clone(),
            bwrap: value("bwrap", 12),
            strace: value("strace", 12),
            java: value("java", 12),
            chromium: self.browser.clone().unwrap_or_else(|| "missing".into()),
        }
    }

    pub(crate) fn descriptor(&self) -> String {
        self.fields().canonical()
    }
}
