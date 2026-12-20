use super::{Result, generated::launch_hook};
use sha2_10::{Digest, Sha256};
use std::{
    env,
    fs::{self, File, Permissions},
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const CURRENT: &str = ".tools/context-current";
const GENERATIONS: &str = ".tools/context-generations";
const MARK: &str = ".tools/context-verified";
const SOURCE_MARKS: &str = ".tools/context-sources";

fn selected() -> Result<PathBuf> {
    let target = fs::read_link(CURRENT)?;
    let name = target
        .strip_prefix("context-generations")?
        .to_str()
        .ok_or("invalid generation")?;
    if !name.starts_with("gen.") || name.contains(['/', '\n']) || name.contains("..") {
        return Err("invalid generation".into());
    }
    let dir = Path::new(GENERATIONS).join(name);
    if dir.is_symlink() {
        return Err("generation is a symlink".into());
    }
    Ok(dir)
}

fn entry(path: &Path) -> Result<String> {
    let name = path.to_str().ok_or("non-UTF8 hook path")?;
    if name.contains(['\n', '\\']) {
        return Err("unsupported hook path".into());
    }
    let mut hash = Sha256::new();
    io::copy(&mut File::open(path)?, &mut hash)?;
    Ok(format!("{:x}  {name}\n", hash.finalize()))
}

fn source_files() -> Result<Vec<PathBuf>> {
    fn gather(dir: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
        for item in fs::read_dir(dir)? {
            let item = item?;
            let path = item.path();
            if item.file_type()?.is_dir() {
                gather(&path, files)?
            } else if matches!(
                path.extension().and_then(|x| x.to_str()),
                Some("rs" | "sql")
            ) {
                files.push(path)
            }
        }
        Ok(())
    }
    let mut files = vec![];
    for dir in fs::read_dir("crates")? {
        let dir = dir?.path();
        if dir.join("Cargo.toml").is_file() {
            files.push(dir.join("Cargo.toml"));
            gather(&dir.join("src"), &mut files)?;
        }
    }
    files.extend(
        ac_agents::ids()
            .filter_map(ac_agents::agent)
            .map(|a| PathBuf::from(a.hook_settings())),
    );
    files.sort();
    files.extend(
        [
            "vendor/overlord/src/file_state/input_box/row.rs",
            "tools/xtask/main.rs",
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
        ]
        .map(PathBuf::from),
    );
    Ok(files)
}

fn sources() -> Result<String> {
    source_files()?.iter().map(|p| entry(p)).collect()
}

/// What hashing `files` would read, as the file system reports it: a file whose
/// size, inode, modification and change times all stand still has not been
/// written. The change time cannot be set back, so a rewrite always shows.
fn stamp_of(files: &[PathBuf]) -> Result<String> {
    let mut stamp = String::new();
    for path in files {
        let m = path.symlink_metadata()?;
        stamp.push_str(&format!(
            "{} {} {} {} {} {} {}\n",
            path.display(),
            m.len(),
            m.ino(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec()
        ));
    }
    Ok(stamp)
}

fn source_stamp() -> Result<String> {
    stamp_of(&source_files()?)
}

/// Whether `record` was already confirmed by `confirm`. A confirmation that
/// costs more than the rest of a hook is remembered in `mark` and trusted
/// while the record, which names everything the answer depends on, is the same.
fn remembered(mark: &Path, record: &str, confirm: impl FnOnce() -> bool) -> bool {
    if fs::read_to_string(mark).is_ok_and(|seen| seen == record) {
        return true;
    }
    if !confirm() {
        return false;
    }
    let _ = mark
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(mark, record));
    true
}

/// Whether the sources match the manifest of the selected build.
fn source_fresh(dir: &Path, checkout: &Path, stamp: &Result<String>) -> bool {
    let (Ok(stamp), Ok(saved)) = (stamp, fs::read_to_string(dir.join("source.manifest"))) else {
        return false;
    };
    let mut who = Sha256::new();
    who.update(checkout.as_os_str().as_encoded_bytes());
    let mark = Path::new(SOURCE_MARKS).join(format!("{:x}", who.finalize()));
    let record = crate::storage::digest(format!("{}\n{saved}\n{stamp}", dir.display()).as_bytes());
    remembered(&mark, &record, || {
        // The sources are named relative to the checkout, while the marks live beside the build.
        let hashed = env::current_dir().ok().and_then(|back| {
            env::set_current_dir(checkout).ok()?;
            let hashed = sources();
            env::set_current_dir(back).ok()?;
            hashed.ok()
        });
        hashed.is_some_and(|now| now == saved)
    })
}

fn verified(dir: &Path) -> Result<bool> {
    let binary = dir.join("ac-context");
    let manifest = dir.join("binary.manifest");
    let mut stamp = dir.display().to_string();
    for path in [&binary, &manifest] {
        let m = path.symlink_metadata()?;
        if !m.is_file() || (path == &binary && m.mode() & 0o111 == 0) {
            return Ok(false);
        }
        stamp.push_str(&format!(
            " {} {} {} {} {} {}",
            m.len(),
            m.ino(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec()
        ));
    }
    if fs::read_to_string(MARK).is_ok_and(|s| s == stamp) {
        return Ok(true);
    }
    if fs::read_to_string(manifest)? != entry(&binary)? {
        return Ok(false);
    }
    let _ = fs::write(MARK, stamp);
    Ok(true)
}

fn pending_event() -> Result<Option<String>> {
    let Some(runtime) = env::var_os("XDG_RUNTIME_DIR") else {
        return Ok(None);
    };
    let Ok(markers) = fs::read_dir(Path::new(&runtime).join("agent-company/pending")) else {
        return Ok(None);
    };
    let mut event = String::new();
    for marker in markers {
        let name = marker?.file_name();
        if event.is_empty() {
            io::stdin().read_to_string(&mut event)?;
        }
        if event.contains(&format!("\"{}\"", name.to_string_lossy())) {
            return Ok(Some(event));
        }
    }
    Ok(None)
}

fn worktree(cwd: &Path) -> Option<&Path> {
    cwd.ancestors().find(|d| d.join(".git").exists())
}

pub(super) fn current_checkout() -> Result<PathBuf> {
    let cwd = env::current_dir()?;
    Ok(worktree(&cwd).unwrap_or(&cwd).to_path_buf())
}

fn run(provider: &str, pending: bool, event: Option<&str>, warning: impl Fn(&str)) -> Result<()> {
    let cwd = env::current_dir()?;
    let project = ac_agents::agent(provider).and_then(|a| a.hook_project());
    let root = project
        .as_deref()
        .or_else(|| worktree(&cwd))
        .ok_or("missing checkout")?;
    env::set_current_dir(root)?;
    let checkout = env::current_dir()?;
    let stamp = source_stamp();
    if Path::new(".git").is_file()
        && fs::symlink_metadata(CURRENT).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    {
        let admin = PathBuf::from(crate::slots::line(
            &checkout,
            &["rev-parse", "--absolute-git-dir"],
        )?);
        let registry = admin
            .parent()
            .filter(|p| p.ends_with(".git/worktrees"))
            .ok_or("not a linked worktree")?;
        let back = fs::read_to_string(admin.join("gitdir"))?;
        if fs::canonicalize(admin.join(back.trim_end()))? != checkout.join(".git") {
            return Err("worktree registration mismatch".into());
        }
        env::set_current_dir(registry.join("../.."))?;
    }
    let dir = selected()?;
    let binary = env::current_dir()?.join(&dir).join("ac-context");
    let valid = verified(&dir)?;
    let fresh = valid && source_fresh(&dir, &checkout, &stamp);
    let compatible = valid
        && !fresh
        && Command::new(&binary)
            .args(["conversations", "context-hook-version"])
            .output()
            .is_ok_and(|o| o.status.success() && o.stdout.trim_ascii() == b"3");
    if !launch_hook(pending, event.is_some(), valid, fresh, compatible) {
        if valid {
            warning(
                "The last verified context hook cannot report a stale build; input and recovery may be incomplete.",
            );
            return Ok(());
        }
        return Err("unverified".into());
    }
    let mut cmd = Command::new(binary);
    cmd.current_dir(checkout)
        .args(["conversations", "context-hook", provider])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if !fresh {
        cmd.env("AC_CONTEXT_SOURCE_STALE", "1");
    }
    if event.is_some() {
        cmd.stdin(Stdio::piped());
    }
    let mut child = cmd.spawn()?;
    if let Some(input) = event {
        let _ = child
            .stdin
            .take()
            .ok_or("missing stdin")?
            .write_all(input.as_bytes());
    }
    let output = child.wait_with_output()?;
    if output.status.success() {
        io::stdout().write_all(&output.stdout)?
    } else if fresh {
        warning("Agent Company context hook failed; this input may not be captured.")
    } else {
        warning(
            "The last verified context hook failed while sources have changed; this input may not be captured.",
        )
    }
    Ok(())
}

pub(super) fn launch(provider: &str, pending: bool) {
    let input = if pending { pending_event() } else { Ok(None) };
    if pending && matches!(input, Ok(None)) {
        return;
    }
    let event = input.as_ref().ok().and_then(|v| v.as_deref());
    let warning = |message: &str| {
        let reason = format!("{message} Run cargo xtask context-hook-build.");
        if let Some(agent) = ac_agents::agent(provider)
            && let Some(raw) = event
            && let Ok(value) = serde_json::from_str(raw)
            && let Ok(Some(hook)) = ac_agents::hook(&value)
        {
            print!("{}", agent.hook_warning(&hook, &value, &reason));
        } else {
            println!("{}", serde_json::json!({"systemMessage":reason}));
        }
    };
    if input.is_err() || run(provider, pending, event, warning).is_err() {
        warning(
            "Agent Company context hook is unavailable or its executable failed verification; this input may not be captured.",
        )
    }
}

// Only for an entire released checkout being discarded under the slot lock.
// A generation is sealed against unlink. The configured slot root may be reached
// through links like any configured path; never follow one from there into the
// old `tree`, nor change the mode of a payload (which may have other hard links).
pub(crate) fn retire_slot_hooks(root: &Path, tree: &Path) -> Result<()> {
    use rustix::fs::{AtFlags, Dir, Mode, OFlags, fchmod, open, openat, unlinkat};

    let flags = OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut tools = open(root, OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty())?;
    for part in tree.join(".tools").iter() {
        let Ok(next) = openat(&tools, part, flags, Mode::empty()) else {
            return Ok(());
        };
        tools = next;
    }
    let Ok(root) = openat(&tools, "context-generations", flags, Mode::empty()) else {
        return Ok(());
    };
    if let Err(err) = unlinkat(&tools, "context-current", AtFlags::empty())
        && err != rustix::io::Errno::NOENT
    {
        return Ok(()); // No detachable selector. Let normal tree removal decide.
    }
    for entry in Dir::read_from(&root)? {
        let entry = entry?;
        let name = entry.file_name();
        if !name.to_bytes().starts_with(b"gen.") {
            continue;
        }
        let Ok(dir) = openat(&root, name, flags, Mode::empty()) else {
            continue;
        };
        let dir = File::from(dir);
        let meta = dir.metadata()?;
        if meta.uid() == rustix::process::geteuid().as_raw() && meta.mode() & 0o7777 == 0o555 {
            fchmod(&dir, Mode::from_raw_mode(0o755))?;
            for file in ["ac-context", "binary.manifest", "source.manifest"] {
                let _ = unlinkat(&dir, file, AtFlags::empty());
            }
            fchmod(&dir, Mode::from_raw_mode(0o555))?;
        }
    }
    Ok(())
}

fn prune(current: &Path) -> Result<()> {
    let mut paths = vec![];
    for dir in fs::read_dir(GENERATIONS)? {
        let dir = dir?;
        if dir.file_name().to_string_lossy().starts_with("gen.") && dir.path() != current {
            paths.push((dir.metadata()?.modified()?, dir.path()));
        }
    }
    paths.sort_unstable_by(|a, b| b.cmp(a));
    let (mut kept, mut links) = (1, 0);
    for (_, p) in paths {
        if p.is_symlink() {
            links += 1;
            if links > 30 {
                fs::remove_file(p)?
            }
        } else if kept < 3 {
            kept += 1
        } else {
            fs::set_permissions(&p, Permissions::from_mode(0o755))?;
            fs::remove_dir_all(&p)?;
            if links < 30 {
                symlink("../context-current", &p)?;
                links += 1;
            }
        }
    }
    Ok(())
}

pub(super) fn build() -> Result<()> {
    if Path::new(".tools").is_symlink() || Path::new(GENERATIONS).is_symlink() {
        return Err("hook generations must belong to this checkout".into());
    }
    fs::create_dir_all(GENERATIONS)?;
    let lock = File::create(".tools/context-build.lock")?;
    lock.lock()?;
    let before = sources()?;
    if let Ok(dir) = selected()
        && verified(&dir).unwrap_or(false)
        && fs::read_to_string(dir.join("source.manifest")).is_ok_and(|s| s == before)
    {
        return Ok(());
    }
    let size = Command::new("du").args(["-sm", "target/debug"]).output()?;
    if String::from_utf8_lossy(&size.stdout)
        .split_whitespace()
        .next()
        .and_then(|n| n.parse::<u64>().ok())
        .is_some_and(|n| n > 6144)
    {
        let _ = Command::new("cargo")
            .args(["clean", "-p", "ac-cli"])
            .status();
    }
    if !Command::new("cargo")
        .args(["build", "--locked", "--bin", "ac"])
        .status()?
        .success()
    {
        return Err("hook build failed".into());
    }
    let temp = tempfile::Builder::new()
        .prefix("gen.")
        .tempdir_in(GENERATIONS)?;
    let dir = Path::new(GENERATIONS).join(temp.path().file_name().ok_or("missing generation")?);
    let binary = dir.join("ac-context");
    fs::copy("target/debug/ac", &binary)?;
    if let Ok(status) = Command::new("strip").arg(&binary).status()
        && !status.success()
    {
        return Err("strip failed".into());
    }
    if sources()? != before {
        return Err(
            "Hook sources changed during build; retry cargo xtask context-hook-build.".into(),
        );
    }
    for (name, body) in [
        ("source.manifest", before),
        ("binary.manifest", entry(&binary)?),
    ] {
        let path = dir.join(name);
        fs::write(&path, body)?;
        fs::set_permissions(path, Permissions::from_mode(0o444))?;
    }
    fs::set_permissions(binary, Permissions::from_mode(0o555))?;
    let swap = tempfile::tempdir_in(".tools")?;
    let link = swap.path().join("next");
    symlink(dir.strip_prefix(".tools")?, &link)?;
    fs::set_permissions(&dir, Permissions::from_mode(0o555))?;
    let _ = temp.keep();
    fs::rename(link, CURRENT)?;
    prune(&dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_confirmed_record_is_trusted_until_the_record_changes() {
        let temp = tempfile::tempdir().unwrap();
        let mark = temp.path().join("marks/checkout");
        let calls = Cell::new(0);
        let confirm = |ok: bool| {
            let calls = &calls;
            move || {
                calls.set(calls.get() + 1);
                ok
            }
        };
        assert!(remembered(&mark, "one", confirm(true)));
        assert!(remembered(&mark, "one", confirm(false)));
        assert_eq!(calls.get(), 1, "the second hook must not confirm again");
        assert!(!remembered(&mark, "two", confirm(false)));
        assert_eq!(calls.get(), 2, "a changed record must be confirmed anew");
        assert!(
            !remembered(&mark, "two", confirm(false)),
            "a refused record is never remembered"
        );
        assert_eq!(calls.get(), 3);
        assert!(
            remembered(&mark, "one", confirm(false)),
            "the old record still stands"
        );
    }

    #[test]
    fn rewriting_a_source_changes_its_stamp_even_at_the_same_size() {
        let temp = tempfile::tempdir().unwrap();
        let (a, b) = (temp.path().join("a.rs"), temp.path().join("b.rs"));
        fs::write(&a, "fn one() {}").unwrap();
        fs::write(&b, "fn two() {}").unwrap();
        let files = [a.clone(), b];
        let before = stamp_of(&files).unwrap();
        assert_eq!(stamp_of(&files).unwrap(), before, "reading changes nothing");
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(&a, "fn uno() {}").unwrap();
        assert_ne!(stamp_of(&files).unwrap(), before);
        assert!(stamp_of(&[temp.path().join("gone.rs")]).is_err());
    }
}
