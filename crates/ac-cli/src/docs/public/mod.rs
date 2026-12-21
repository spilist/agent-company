mod scan;
#[cfg(test)]
mod tests;

use super::generated::inventory_accepts;
use scan::{Scanner, manuscript};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{self, Seek, Write},
    path::Path,
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Inventory = BTreeMap<String, u64>;
type Hits = Vec<(usize, &'static str, String)>;
const FILE: &str = "tools/public-exceptions.txt";
const BEFORE: &str = "83037150745d0e089ae7937f3c271f3eb621fc06";

pub(super) const HOOK: &str = ".githooks/pre-push";
pub(super) const DISPATCH: &str = concat!(
    "#!",
    "/usr/bin/env -S cargo run --quiet --locked -- docs pre-push\n"
);

struct Check<'a> {
    root: &'a Path,
    scanner: Scanner,
    cache: HashMap<String, Hits>,
    baseline: Option<Inventory>,
}

#[derive(Default)]
struct Snapshot {
    listed: Option<Inventory>,
    found: Inventory,
    locations: BTreeMap<String, usize>,
}

impl Snapshot {
    fn add(&mut self, path: &str, hits: &Hits) {
        for (n, kind, fingerprint) in hits {
            let row = format!("{path}\t{kind}\t{fingerprint}\tmain");
            self.locations.insert(row.clone(), *n);
            *self.found.entry(row).or_default() += 1;
        }
    }

    fn scan_files(&mut self, scanner: &mut Scanner, files: &mut Vec<(&str, Vec<u8>)>) {
        let contents: Vec<_> = files.iter().map(|(_, bytes)| bytes.as_slice()).collect();
        let hits = scanner.batch(&contents);
        for ((path, _), hits) in files.drain(..).zip(hits) {
            self.add(path, &hits);
        }
    }

    fn validate(&self, rev: &str, prior: &Inventory) -> Result<bool> {
        let listed = self
            .listed
            .as_ref()
            .ok_or_else(|| format!("{rev}: missing {FILE}"))?;
        let mut ok = true;
        for row in self
            .locations
            .keys()
            .chain(listed.keys().filter(|key| !self.found.contains_key(*key)))
        {
            let count = |map: &Inventory| map.get(row).copied().unwrap_or(0);
            if !inventory_accepts(count(&self.found), count(listed), count(prior)) {
                if let Some(n) = self.locations.get(row) {
                    let (path, rest) = row.split_once('\t').unwrap();
                    eprintln!(
                        "{rev}: {path}:{n}: private {} (keep in workspace)",
                        rest.split('\t').next().unwrap()
                    );
                } else {
                    eprintln!("{rev}: stale or unknown {FILE} entry");
                }
                ok = false;
            }
        }
        Ok(ok)
    }
}

fn inventory(bytes: &[u8]) -> Result<Inventory> {
    let mut rows = Inventory::new();
    for row in std::str::from_utf8(bytes)?.lines() {
        *rows.entry(row.to_owned()).or_default() += 1;
    }
    Ok(rows)
}

impl<'a> Check<'a> {
    fn new(root: &'a Path) -> Result<Self> {
        Ok(Self {
            root,
            scanner: Scanner::new()?,
            cache: HashMap::new(),
            baseline: None,
        })
    }

    fn git(&self, args: &[&str]) -> Result<Vec<u8>> {
        let output = Command::new("git")
            .current_dir(self.root)
            .args(args)
            .output()?;
        if !output.status.success() {
            return Err(format!(
                "public check: git {} failed, verify history and origin/main",
                args[0]
            )
            .into());
        }
        Ok(output.stdout)
    }

    fn require_pre_adoption(&self, rev: &str) -> Result<()> {
        if !self
            .git(&[
                "log",
                "--full-history",
                "-1",
                "--format=%H",
                rev,
                "--",
                FILE,
            ])?
            .is_empty()
        {
            return Err(format!("{rev}: deleted {FILE}").into());
        }
        Ok(())
    }

    fn allowance(&mut self, rev: &str) -> Result<Inventory> {
        if !self.git(&["ls-tree", rev, "--", FILE])?.is_empty() {
            return inventory(&self.git(&["show", &format!("{rev}:{FILE}")])?);
        }
        self.require_pre_adoption(rev)?;
        if let Some(baseline) = &self.baseline {
            return Ok(baseline.clone());
        }
        let baseline = self.snapshot(Some(BEFORE))?.found;
        self.baseline = Some(baseline.clone());
        Ok(baseline)
    }

    fn snapshot(&mut self, rev: Option<&str>) -> Result<Snapshot> {
        let rows = match rev {
            Some(id) => self.git(&["ls-tree", "-rz", id])?,
            None => self.git(&[
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
            ])?,
        };
        let mut result = Snapshot::default();
        let mut pending = Vec::new();
        let mut files = Vec::new();
        let mut size = 0;
        for row in std::str::from_utf8(&rows)?.split_terminator('\0') {
            let (meta, path) = if rev.is_some() {
                row.split_once('\t').ok_or("bad Git tree")?
            } else {
                ("", row)
            };
            if path.contains(['\n', '\r', '\t'])
                || !self.scanner.inspect(path.as_bytes()).is_empty()
            {
                return Err("private or invalid filename (redacted)".into());
            }
            if manuscript(path) {
                return Err(format!(
                    "{}: {path}: workspace manuscript",
                    rev.unwrap_or("worktree")
                )
                .into());
            }
            if let Some(id) = rev {
                let (_, oid) = meta.split_once(" blob ").ok_or("unsupported Git object")?;
                if path == FILE {
                    result.listed =
                        Some(inventory(&self.git(&["show", &format!("{id}:{FILE}")])?)?);
                } else if let Some(hits) = self.cache.get(oid) {
                    result.add(path, hits);
                } else {
                    pending.push((path, oid));
                }
            } else {
                let file = self.root.join(path);
                let bytes = match fs::symlink_metadata(&file) {
                    Ok(m) if m.is_symlink() => {
                        fs::read_link(file)?.as_os_str().as_encoded_bytes().to_vec()
                    }
                    Ok(m) if m.is_file() => fs::read(file)?,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                    _ => return Err(format!("unreadable file: {path}").into()),
                };
                if path == FILE {
                    result.listed = Some(inventory(&bytes)?);
                } else {
                    size += bytes.len();
                    files.push((path, bytes));
                    if size >= 8 * 1024 * 1024 || files.len() >= 2048 {
                        result.scan_files(&mut self.scanner, &mut files);
                        size = 0;
                    }
                }
            }
        }
        result.scan_files(&mut self.scanner, &mut files);
        if !pending.is_empty() {
            let data = read_objects(self.root, &pending)?;
            let blobs = split_objects(&data, &pending)?;
            for ((path, oid), hits) in pending.into_iter().zip(self.scanner.batch(&blobs)) {
                result.add(path, &hits);
                self.cache.insert(oid.into(), hits);
            }
        }
        Ok(result)
    }

    fn history(&mut self, base: &str, tip: &str) -> Result<bool> {
        let tip = String::from_utf8(self.git(&["rev-parse", "--verify", tip])?)?;
        let tip = tip.trim();
        let commits = self.git(&[
            "rev-list",
            "--reverse",
            "--topo-order",
            "--parents",
            tip,
            "--not",
            base,
        ])?;
        if commits.is_empty() && self.git(&["ls-tree", tip, "--", FILE])?.is_empty() {
            return Err(format!("{tip}: missing {FILE}").into());
        }
        for line in std::str::from_utf8(&commits)?.lines() {
            let mut ids = line.split_ascii_whitespace();
            let rev = ids.next().ok_or("missing commit")?;
            if ids.clone().next().is_none() {
                return Err("public check requires complete shared history".into());
            }
            let message = self.git(&["show", "-s", "--format=%B", rev])?;
            if let Some((n, kind, _)) = self.scanner.inspect(&message).first() {
                eprintln!("{rev}: commit message:{n}: private {kind}");
                return Ok(false);
            }
            let mut snapshot = self.snapshot(Some(rev))?;
            if rev != tip && snapshot.listed.is_none() {
                self.require_pre_adoption(rev)?;
                snapshot.listed = Some(snapshot.found.clone());
            }
            for parent in ids {
                if !snapshot.validate(rev, &self.allowance(parent)?)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}

pub(super) fn verify(base: &str) -> Result<bool> {
    let mut check = Check::new(Path::new("."))?;
    if !check.history(base, "HEAD")? {
        return Ok(false);
    }
    check
        .snapshot(None)?
        .validate("worktree", &check.allowance("HEAD")?)
}

pub(crate) fn push(root: &Path, tip: &str) -> Result<bool> {
    let mut check = Check::new(root)?;
    if !matches!(tip.len(), 40 | 64)
        || !tip.bytes().all(|b| b.is_ascii_hexdigit())
        || check.git(&["cat-file", "-t", tip])? != b"commit\n"
    {
        return Err("public check requires a full commit ID".into());
    }
    check.history("refs/remotes/origin/main", tip)
}

pub(super) fn hook() -> Result<bool> {
    for line in io::stdin().lines() {
        let line = line?;
        let fields: Vec<_> = line.split_whitespace().collect();
        let [_, tip, destination, _] = fields.as_slice() else {
            return Err("bad push record".into());
        };
        if tip.bytes().all(|b| b == b'0') {
            continue;
        }
        if destination.starts_with("refs/ac-verify/") {
            let check = Check::new(Path::new("."))?;
            if check.git(&["cat-file", "-t", tip])? != b"blob\n"
                || std::str::from_utf8(&check.git(&["cat-file", "-s", tip])?)?
                    .trim()
                    .parse::<usize>()?
                    > 512
                || !crate::workspace::verify_receipt::public_blob(
                    destination,
                    &check.git(&["cat-file", "blob", tip])?,
                )
            {
                return Err("invalid verification receipt ref or blob".into());
            }
        } else if !push(Path::new("."), tip)? {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(super) fn read_objects(root: &Path, pending: &[(&str, &str)]) -> Result<Vec<u8>> {
    let mut requests = tempfile::tempfile()?;
    for (_, oid) in pending {
        writeln!(requests, "{oid}")?;
    }
    requests.rewind()?;
    let output = Command::new("git")
        .current_dir(root)
        .args(["cat-file", "--batch"])
        .stdin(requests)
        .output()?;
    if !output.status.success() {
        return Err("cannot read Git objects".into());
    }
    Ok(output.stdout)
}
pub(super) fn split_objects<'a>(
    mut bytes: &'a [u8],
    pending: &[(&str, &str)],
) -> Result<Vec<&'a [u8]>> {
    let mut blobs = Vec::with_capacity(pending.len());
    for (_, oid) in pending {
        let end = bytes
            .iter()
            .position(|b| *b == b'\n')
            .ok_or("missing blob")?;
        let size = std::str::from_utf8(&bytes[..end])?
            .strip_prefix(&format!("{oid} blob "))
            .ok_or("unexpected Git object")?
            .parse()?;
        let (blob, rest) = bytes[end + 1..]
            .split_at_checked(size)
            .ok_or("truncated blob")?;
        bytes = rest.strip_prefix(b"\n").ok_or("truncated Git response")?;
        blobs.push(blob);
    }
    Ok(blobs)
}
