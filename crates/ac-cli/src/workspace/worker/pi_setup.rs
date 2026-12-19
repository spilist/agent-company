use super::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

const MANIFEST: &str = ".ac-pi-manifest.json";
const FILES: &[(&str, &str)] = &[
    (
        "models.json",
        include_str!("../../../assets/pi/models.json"),
    ),
    (
        "extensions/subagent/agents.ts",
        include_str!("../../../assets/pi/extensions/subagent/agents.ts"),
    ),
    (
        "extensions/subagent/index.ts",
        include_str!("../../../assets/pi/extensions/subagent/index.ts"),
    ),
    (
        "extensions/ac-policy.ts",
        include_str!("../../../assets/pi/extensions/ac-policy.ts"),
    ),
    (
        "extensions/overlord-request-preview.ts",
        include_str!("../../../../../vendor/overlord/assets/pi-request-preview.ts"),
    ),
    (
        "agents/scout.md",
        include_str!("../../../assets/pi/agents/scout.md"),
    ),
    (
        "agents/planner.md",
        include_str!("../../../assets/pi/agents/planner.md"),
    ),
    (
        "agents/reviewer.md",
        include_str!("../../../assets/pi/agents/reviewer.md"),
    ),
    (
        "agents/worker.md",
        include_str!("../../../assets/pi/agents/worker.md"),
    ),
];

const LEGACY: &[(&str, &str)] = &[
    (
        "models.json",
        "1393132f2852733bf42d209edabd03158a68946502036a50a1cdc5ff11d35be4",
    ),
    (
        "extensions/subagent/index.ts",
        "530aeb84f0d5de60716c50b267bbe53a3b28824fab9534964f339b19b74ecfa0",
    ),
    (
        "extensions/subagent/agents.ts",
        "cc85ecd33b89aa575bea3d2a9a9da7654a6305da4de02e5041aa5342a1de29b4",
    ),
    (
        "agents/scout.md",
        "36070d67a870ee051b32fe35db4d4ed173b86c2c0204a54d74e283979626215e",
    ),
    (
        "agents/planner.md",
        "d9f97d6812dbfa9a8c2d11ee5d988cb9af33fe2c06d548dc3d2ad92bbbb4fb66",
    ),
    (
        "agents/reviewer.md",
        "bcf9d560205f33eebc69f5d4d32dd9bbf0bdcf7e3ed39b601db43558e1af7515",
    ),
    (
        "agents/worker.md",
        "e7c6ae3565c8fb9984791d54b57406cfa686fcd1a7e367e2d46d66b3ea0752df",
    ),
];

#[derive(Default, Deserialize, Serialize)]
struct Owned(BTreeMap<String, String>);

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn root() -> Result<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or("HOME must be an absolute path to install Pi")?;
    let root = std::env::var_os("PI_CODING_AGENT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".pi/agent"));
    if !root.is_absolute() {
        return Err("PI_CODING_AGENT_DIR must be an absolute path to install Pi".into());
    }
    Ok(root)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or("Pi install target has no parent")?;
    fs::create_dir_all(parent)?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    let temp = parent.join(format!(".{name}.ac-pi-{}.tmp", std::process::id()));
    let outcome = (|| -> Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if outcome.is_err() {
        let _ = fs::remove_file(&temp);
    }
    outcome
}

fn install_at(root: &Path) -> Result<BTreeMap<&'static str, &'static str>> {
    fs::create_dir_all(root)?;
    let manifest_path = root.join(MANIFEST);
    let owned: Owned = match fs::read(&manifest_path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|_| "The ac Pi ownership manifest is not valid JSON")?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Owned::default(),
        Err(error) => return Err(error.into()),
    };
    let mut changed = BTreeMap::new();
    for &(relative, text) in FILES {
        let path = root.join(relative);
        let wanted = digest(text.as_bytes());
        match fs::read(&path) {
            Ok(current) if digest(&current) == wanted => {}
            Ok(current) => {
                let current = digest(&current);
                let old_owned = owned.0.contains_key(relative);
                let known_legacy = LEGACY
                    .iter()
                    .any(|(name, hash)| *name == relative && *hash == current);
                if !old_owned && !known_legacy {
                    return Err(format!(
                        "Refused modified Pi file {}; move it aside or restore it before installing",
                        path.display()
                    )
                    .into());
                }
                write_atomic(&path, text.as_bytes())?;
                changed.insert(relative, "replaced");
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                write_atomic(&path, text.as_bytes())?;
                changed.insert(relative, "installed");
            }
            Err(error) => return Err(error.into()),
        }
    }
    let manifest = Owned(
        FILES
            .iter()
            .map(|(relative, text)| ((*relative).into(), digest(text.as_bytes())))
            .collect(),
    );
    write_atomic(
        &manifest_path,
        (serde_json::to_string_pretty(&manifest)? + "\n").as_bytes(),
    )?;
    Ok(changed)
}

pub(super) fn install() -> Result<serde_json::Value> {
    let version = Command::new("pi")
        .arg("--version")
        .output()
        .map_err(|_| "Pi is not installed; install @earendil-works/pi-coding-agent 1.10.0 first")?;
    if !version.status.success() || String::from_utf8_lossy(&version.stdout).trim() != "1.10.0" {
        return Err("Pi 1.10.0 is required for the reviewed worker assets".into());
    }
    let root = root()?;
    let changed = install_at(&root)?;
    Ok(serde_json::json!({
        "root": root,
        "version": "1.10.0",
        "changed": changed,
        "files": FILES.len(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_policy_excludes_parallel_attempts_and_honors_retry_after() {
        let root = tempfile::tempdir().unwrap();
        let policy = root.path().join("ac-policy.ts");
        let source = include_str!("../../../assets/pi/extensions/ac-policy.ts")
            .replace(
                "import { getAgentDir, type ExtensionAPI } from \"@earendil-works/pi-coding-agent\";",
                "type ExtensionAPI = any;",
            )
            .replace("getAgentDir()", "process.env.TEST_AGENT_DIR!");
        fs::write(&policy, source).unwrap();
        let harness = root.path().join("policy.mts");
        fs::write(
            &harness,
            r#"import assert from "node:assert/strict";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

process.env.TEST_AGENT_DIR = process.argv[2];
process.env.AC_WORKER_CONCURRENCY_PI = "1";
process.env.AC_WORKER_PI = "1";
const install = (await import(pathToFileURL(process.argv[3]).href)).default;
const context = { model: { provider: "opengateway", id: "deepseek/deepseek-v4.1-flash-eco" }, cwd: process.argv[2] };
const worker = () => { const handlers = {}; install({ on(name, handler) { handlers[name] = handler; return () => {}; } }); return handlers; };
const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const settled = async (promise, ms) => { let done = false; promise.then(() => { done = true; }); await wait(ms); return done; };
const first = worker();
const second = worker();
await first.before_provider_request({}, context);
let secondDone = false;
const secondRequest = second.before_provider_request({}, context).then(() => { secondDone = true; });
await wait(100);
assert.equal(secondDone, false);
first.after_provider_response({ status: 429, headers: { "Retry-After": "0.2" } });
first.message_end({ message: { role: "assistant" } });
await secondRequest;
assert.equal(secondDone, true);
second.agent_end();
const third = worker();
mkdirSync(join(process.argv[2], ".ac-pi-leases"), { recursive: true });
writeFileSync(join(process.argv[2], ".ac-pi-leases", "slot-0.json"), JSON.stringify({ pid: 99999999 }));
await third.before_provider_request({}, context);
third.session_shutdown();
delete process.env.AC_WORKER_PI;
install({ on() { throw new Error("ordinary Pi must not receive the worker policy"); } });
"#,
        )
        .unwrap();
        let status = Command::new("node")
            .arg("--experimental-strip-types")
            .arg(&harness)
            .arg(root.path())
            .arg(&policy)
            .status()
            .unwrap();
        assert!(status.success());
    }

    #[test]
    fn repeat_is_unchanged_and_owned_drift_is_repaired() {
        let root = tempfile::tempdir().unwrap();
        let first = install_at(root.path()).unwrap();
        assert_eq!(first.len(), FILES.len());
        assert!(install_at(root.path()).unwrap().is_empty());
        let agents = root.path().join("extensions/subagent/agents.ts");
        fs::write(&agents, "changed").unwrap();
        let repaired = install_at(root.path()).unwrap();
        assert_eq!(
            repaired.get("extensions/subagent/agents.ts"),
            Some(&"replaced")
        );
        assert_eq!(
            digest(&fs::read(agents).unwrap()),
            digest(FILES[1].1.as_bytes())
        );
    }

    #[test]
    fn foreign_file_is_preserved() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("agents")).unwrap();
        fs::write(root.path().join("agents/worker.md"), "mine").unwrap();
        let error = install_at(root.path()).err().unwrap().to_string();
        assert!(error.contains("Refused modified Pi file"));
        assert_eq!(
            fs::read_to_string(root.path().join("agents/worker.md")).unwrap(),
            "mine"
        );
    }
}
