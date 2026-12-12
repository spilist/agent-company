use super::generated::{inventory_accepts, source_allowed, workflow_allowed};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Counts = BTreeMap<String, u64>;
const FILE: &str = "tools/non-rust.tsv";
const PREDECESSOR: &str = "0fa2b74104ffb2f3f56851c51ce201774b865cde";

fn git(args: &[&str]) -> Result<Vec<u8>> {
    let out = Command::new("git").args(args).output()?;
    if !out.status.success() {
        return Err(format!("git {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(out.stdout)
}

fn base() -> Result<String> {
    let event = env::var("GITHUB_EVENT_NAME").unwrap_or_default();
    let rev = match event.as_str() {
        "pull_request" | "push" => {
            let body: Value = serde_json::from_slice(&fs::read(env::var("GITHUB_EVENT_PATH")?)?)?;
            let sha = if event == "push" {
                &body["before"]
            } else {
                &body["pull_request"]["base"]["sha"]
            };
            sha.as_str().ok_or("missing event base")?.to_owned()
        }
        _ => {
            let rev = String::from_utf8(git(&["merge-base", "HEAD", "origin/main"])?)?;
            let head = String::from_utf8(git(&["rev-parse", "HEAD"])?)?;
            if rev == head {
                "HEAD^1".into()
            } else {
                rev.trim().into()
            }
        }
    };
    Ok(String::from_utf8(git(&[
        "rev-parse",
        "--verify",
        &format!("{rev}^{{commit}}"),
    ])?)?
    .trim()
    .into())
}

fn read_list(bytes: &[u8]) -> Result<Counts> {
    let mut counts = Counts::new();
    for row in std::str::from_utf8(bytes)?.lines() {
        let mut fields = row.split('\t');
        let (Some(path), Some(count), Some(owner), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(format!("bad {FILE} row {row:?}").into());
        };
        let n = count.parse()?;
        if n == 0 || owner.trim().is_empty() || counts.insert(path.into(), n).is_some() {
            return Err(format!("invalid or duplicate {FILE} row {row:?}").into());
        }
    }
    Ok(counts)
}

fn rust_calls(text: &str) -> u64 {
    static SHELL: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"\b(?:command|suite|run)\s*\(\s*"(?:/(?:usr/(?:local/)?)?bin/)?(?:sh|bash|zsh|fish|pwsh)"\s*[,)]"#).unwrap()
    });
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let mut n = text.matches(concat!("#!", "/")).count() + SHELL.find_iter(text).count();
    if !compact.contains("Command::new") && !compact.contains("\"-c\"") {
        return n as u64;
    }
    for name in [
        "sh", "bash", "zsh", "fish", "python", "python3", "perl", "ruby", "node", "deno", "bun",
        "curl", "pwsh",
    ] {
        for dir in ["", "/bin/", "/usr/bin/", "/usr/local/bin/"] {
            let arg = format!("{dir}{name}");
            n += compact.matches(&format!("Command::new(\"{arg}\")")).count();
            n += compact.matches(&format!("\"{arg}\",\"-c\"")).count();
        }
    }
    n as u64
}

fn commands(path: &str, text: &str) -> Result<u64> {
    if path.ends_with("package.json") {
        let json: Value = serde_json::from_str(text)?;
        return Ok(json["scripts"].as_object().into_iter().flatten().filter(|(_,v)| {
            path!="web/package.json" || !matches!(v.as_str(),Some("node build.mjs"|"node journal.mjs"|"vite build"|"svelte-kit sync && svelte-check --tsgo --tsconfig ./tsconfig.json --fail-on-warnings"))
        }).count() as u64);
    }
    if path.ends_with("hooks.json")
        || path.ends_with("settings.json")
        || path.ends_with("extension.json")
    {
        let json: Value = serde_json::from_str(text)?;
        let mut commands = vec![&json];
        let mut bad = 0;
        while let Some(value) = commands.pop() {
            match value {
                Value::Array(items) => commands.extend(items),
                Value::Object(map) => {
                    if let Some(v) = map.get("command")
                        && !v.as_str().is_some_and(|cmd| {
                            ac_agents::ids().any(|id| {
                                ["launch", "pending"]
                                    .iter()
                                    .any(|action| cmd == format!("ac conversations {action} {id}"))
                            })
                        })
                    {
                        bad += 1;
                    }
                    commands.extend(map.values());
                }
                _ => (),
            }
        }
        return Ok(bad);
    }
    Ok(0)
}

fn workflow(text: &str) -> Result<u64> {
    fn inspect(value: &Value) -> u64 {
        match value {
            Value::Array(rows) => rows.iter().map(inspect).sum(),
            Value::Object(entries) => {
                let direct = entries
                    .get("run")
                    .and_then(Value::as_str)
                    .is_some_and(|command| {
                        command.strip_prefix("cargo xtask ").is_some_and(|target| {
                            target == "web-browser --with-deps"
                                || (!target.is_empty()
                                    && target.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'))
                        })
                    });
                u64::from(!workflow_allowed(
                    entries.contains_key("run"),
                    direct,
                    entries.contains_key("shell"),
                )) + entries.values().map(inspect).sum::<u64>()
            }
            _ => 0,
        }
    }
    let data: Value = serde_saphyr::from_str(text).map_err(|e| e.to_string())?;
    Ok(inspect(&data))
}

fn violations(path: &str, executable: bool, bytes: &[u8]) -> Result<u64> {
    if path == super::public::HOOK && executable && bytes == super::public::DISPATCH.as_bytes() {
        return Ok(0);
    }
    if path == ".githooks/pre-commit"
        && executable
        && bytes == concat!("#!", "/usr/bin/env -S cargo xtask pre-commit\n").as_bytes()
    {
        return Ok(0);
    }
    let ext = Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let text = String::from_utf8_lossy(bytes);
    if path == FILE && !executable {
        return Ok(0);
    }
    if source_allowed(
        false,
        false,
        path == "install.sh"
            && executable
            && bytes.starts_with(concat!("#!", "/bin/sh\n").as_bytes()),
        false,
    ) {
        return Ok(0);
    }
    if executable || bytes.starts_with(b"#!") && !bytes.starts_with(b"#![") {
        return Ok(1);
    }
    let svelte = ((path.starts_with("web/src/") || path.starts_with("vendor/overlord/web/src/"))
        && matches!(ext, "svelte" | "ts" | "css")
        && !text.contains("node:child_process")
        && !text.contains("from 'node:")
        && !text.contains("from \"node:"))
        || matches!(
            path,
            "web/src/app.html"
                | "web/build.mjs"
                | "web/journal.mjs"
                | "web/render.mjs"
                | "web/vite.config.ts"
                | "vendor/overlord/vite.config.ts"
                | "vendor/overlord/web/index.html"
                | "vendor/overlord/web/design.html"
        );
    let formal = matches!(ext, "lean" | "tla" | "cfg") && path.contains("/spec/");
    if source_allowed(ext == "rs", formal, false, svelte) {
        return Ok(if ext == "rs" { rust_calls(&text) } else { 0 });
    }
    Ok(match ext {
        "json" => commands(path, &text)?,
        "service" | "timer" => text
            .lines()
            .map(str::trim_start)
            .filter(|l| {
                l.starts_with("Exec")
                    && !l.starts_with("ExecStart=%h/.local/share/agent-company/runtime/current/ac ")
            })
            .count() as u64,
        "yml" | "yaml"
            if path.starts_with(".github/workflows/") || path.starts_with(".github/actions/") =>
        {
            workflow(&text)?
        }
        "yml" | "yaml" if path.contains(".github/") => text
            .lines()
            .filter(|l| l.trim_start_matches([' ', '-']).starts_with("run:"))
            .count()
            .max(1) as u64,
        "md" | "txt" | "lock" | "toml" | "png" | "svg" | "woff2" | "webmanifest" | "yaml"
        | "css" => 0,
        _ if matches!(
            path.rsplit('/').next(),
            Some("LICENSE" | "lean-toolchain" | ".node-version" | ".gitignore")
        ) =>
        {
            0
        }
        _ => 1,
    })
}

fn unlinked_typescript(files: BTreeMap<String, String>, counts: &mut Counts) {
    let mut reached = BTreeSet::new();
    let mut pending: Vec<_> = files
        .keys()
        .filter(|p| {
            !p.ends_with(".ts")
                || *p == "web/vite.config.ts"
                || (p.starts_with("web/src/routes/")
                    && (p.ends_with("/+layout.ts") || p.ends_with("/+page.ts")))
        })
        .cloned()
        .collect();
    while let Some(path) = pending.pop() {
        if !reached.insert(path.clone()) {
            continue;
        }
        let Some(text) = files.get(&path) else {
            continue;
        };
        for (i, quote) in text.match_indices(['\'', '"']) {
            let prefix = text[..i].trim_end();
            if !["from", "import", "import(", "src="]
                .iter()
                .any(|token| prefix.ends_with(token))
            {
                continue;
            }
            let Some((spec, _)) = text[i + 1..].split_once(quote) else {
                continue;
            };
            if !spec.starts_with("./") && !spec.starts_with("../") && !spec.starts_with("/src/") {
                continue;
            }
            let mut target = Path::new(&path).parent().unwrap().to_owned();
            for part in spec.trim_start_matches('/').split('/') {
                match part {
                    "." => (),
                    ".." => {
                        target.pop();
                    }
                    name => target.push(name),
                }
            }
            let name = target.to_string_lossy();
            for dep in [
                name.to_string(),
                format!("{name}.ts"),
                format!("{}.ts", name.trim_end_matches(".js")),
            ] {
                if files.contains_key(&dep) {
                    pending.push(dep)
                }
            }
        }
    }
    for path in files.into_keys() {
        if !reached.contains(&path) {
            counts.insert(path, 1);
        }
    }
}

fn scan(revision: Option<&str>) -> Result<Counts> {
    let rows = match revision {
        Some(rev) => git(&["ls-tree", "-rz", rev])?,
        None => git(&[
            "ls-files",
            "--stage",
            "--others",
            "--exclude-standard",
            "-z",
        ])?,
    };
    let mut counts = Counts::new();
    let mut web = BTreeMap::new();
    for row in std::str::from_utf8(&rows)?.split_terminator('\0') {
        let (mode, path) = row.split_once('\t').unwrap_or(("", row));
        if path.contains(['\n', '\r', '\t']) || path != row && !mode.starts_with(['1', '0']) {
            return Err("invalid inventory path or mode".into());
        }
        let mut executable = mode.starts_with("100755") || mode.starts_with("120000");
        let bytes = if let Some(rev) = revision {
            git(&["show", &format!("{rev}:{path}")])?
        } else {
            let meta = match fs::symlink_metadata(path) {
                Ok(m) => m,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            executable |= meta.permissions().mode() & 0o111 != 0 || !meta.is_file();
            if meta.is_symlink() {
                fs::read_link(path)?.as_os_str().as_encoded_bytes().to_vec()
            } else if meta.is_file() {
                fs::read(path)?
            } else {
                vec![]
            }
        };
        if mode.starts_with("120000")
            && let Some((_, skill)) = path.split_once("/skills/")
            && bytes == format!("../../.agents/skills/{skill}").as_bytes()
        {
            continue;
        }
        let n = violations(path, executable, &bytes)?;
        if n > 0 {
            counts.insert(path.into(), n);
        } else if (path.starts_with("web/") || path.starts_with("vendor/overlord/web/"))
            && matches!(
                path.rsplit('.').next(),
                Some("ts" | "mjs" | "svelte" | "html")
            )
        {
            web.insert(path.to_string(), String::from_utf8(bytes)?);
        }
    }
    unlinked_typescript(web, &mut counts);
    Ok(counts)
}

pub(super) fn check() -> Result<bool> {
    let hook = super::public::HOOK;
    let meta = fs::symlink_metadata(hook).map_err(|_| format!("Missing {hook} public check"))?;
    if !meta.is_file()
        || meta.permissions().mode() & 0o111 == 0
        || fs::read(hook)? != super::public::DISPATCH.as_bytes()
    {
        return Err(format!("Restore the executable {hook} public check").into());
    }
    let base = base()?;
    let mut prior = if git(&["ls-tree", &base, "--", FILE])?.is_empty() {
        if !git(&["log", "-1", "--format=%H", &base, "--", FILE])?.is_empty() {
            return Err("deleted base inventory".into());
        }
        scan(Some(PREDECESSOR))?
    } else {
        read_list(&git(&["show", &format!("{base}:{FILE}")])?)?
    };
    if !git(&["ls-tree", "HEAD", "--", FILE])?.is_empty() {
        let head = read_list(&git(&["show", &format!("HEAD:{FILE}")])?)?;
        for (path, n) in &mut prior {
            *n = (*n).min(head.get(path).copied().unwrap_or_default());
        }
    }
    let listed = read_list(&fs::read(FILE)?)?;
    let mut found = scan(None)?;
    println!(
        "Non-Rust paths: {} at base, {} now",
        prior.len(),
        found.len()
    );
    for path in listed.keys() {
        found.entry(path.clone()).or_default();
    }
    let mut ok = true;
    for (path, count) in found {
        let old = prior.get(&path).copied().unwrap_or(0);
        let allowance = listed.get(&path).copied().unwrap_or(0);
        if !inventory_accepts(count, allowance, old) {
            eprintln!("{path}\t{count}\tRust required (listed {allowance}, base {old})");
            ok = false;
        }
    }
    Ok(super::public::verify(&base)? && ok)
}

#[test]
fn workflow_only_accepts_direct_build_calls_and_the_install_exception_is_exact() {
    let check = |cmd: &str| workflow(&format!("steps:\n  - run: {cmd}\n")).unwrap();
    assert_eq!(check("cargo xtask ci-rust"), 0);
    for bad in [
        "cargo xtask verify && true",
        "|\n      cargo xtask verify\n      true",
        "sh other",
        "cargo xtask ${{ inputs.name }}",
    ] {
        assert_eq!(check(bad), 1);
    }
    assert_eq!(workflow("steps: [{run: 'echo extra'}]").unwrap(), 1);
    let script = include_bytes!("../../../../install.sh");
    assert_eq!(violations("install.sh", true, script).unwrap(), 0);
    assert_eq!(violations("other/install.sh", true, script).unwrap(), 1);
}
