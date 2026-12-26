use std::{
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let _ = register();
}

fn register() -> Option<()> {
    let registry = PathBuf::from(env::var_os("HOME")?).join(".cache/agent-company/builds");
    let out = PathBuf::from(env::var_os("OUT_DIR")?);
    let profile = out
        .ancestors()
        .find(|path| path.file_name().is_some_and(|name| name == "build"))?
        .parent()?;
    let package = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR")?);
    let checkout = package.parent().and_then(Path::parent)?;
    let mut name = DefaultHasher::new();
    profile.hash(&mut name);
    fs::create_dir_all(&registry).ok()?;
    let record = format!("{}\n{}\n", profile.to_str()?, checkout.to_str()?);
    fs::write(registry.join(format!("{:016x}", name.finish())), record).ok()
}
