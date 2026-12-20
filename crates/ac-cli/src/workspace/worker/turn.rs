use super::{Result, client, reclaim, slots, turn_run};
use crate::journal::store::validate_key;
use crate::workspace::settings::environment_value;
use ac_agents::account::Binding;
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::Write as _,
    path::{Path, PathBuf},
    process::Command,
};

pub(super) const PROVIDER_KEYS: ac_agents::account::ProviderKeys<'static> =
    &crate::workspace::vault::worker_provider_key;

pub(super) struct Ctx<'a> {
    pub(super) store: &'a Path,
    pub(super) endpoint: &'a str,
    pub(super) key: &'a Path,
    pub(super) admin: PathBuf,
    pub(super) acting: &'a str,
    pub(super) name: &'a str,
}

impl Ctx<'_> {
    pub(super) fn view(&self, task: &str) -> Result<Value> {
        client::task_call(self.endpoint, self.key, task)
    }

    pub(super) fn admin_call(&self, key: String, command: Value) -> Result<Value> {
        let request = json!({"key": key, "acting": self.acting, "command": command});
        client::acting_call(
            self.endpoint,
            &self.admin,
            Some(self.key),
            "commands",
            Some(&request),
        )
    }
}

fn turn_dir(store: &Path) -> PathBuf {
    store.join("worker-turns")
}

pub(super) fn record_path(store: &Path, name: &str) -> PathBuf {
    turn_dir(store).join(format!("{name}.json"))
}

pub(super) fn pid_path(store: &Path, name: &str) -> PathBuf {
    turn_dir(store).join(format!("{name}.pid"))
}

pub(super) fn log_path(store: &Path, name: &str) -> PathBuf {
    turn_dir(store).join(format!("{name}.log"))
}

pub(super) fn exists(store: &Path, name: &str) -> bool {
    record_path(store, name).exists()
}

pub(super) fn lock_worker(store: &Path, name: &str) -> Result<File> {
    fs::create_dir_all(turn_dir(store))?;
    let lock = File::create(turn_dir(store).join(format!("{name}.lock")))?;
    lock.lock()?;
    Ok(lock)
}

pub(super) fn load(store: &Path, name: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(record_path(
        store, name,
    ))?)?)
}

pub(super) fn save(store: &Path, name: &str, record: &Value) -> Result<()> {
    let path = record_path(store, name);
    let staged = path.with_extension("json.new");
    let mut file = File::create(&staged)?;
    file.write_all(serde_json::to_string_pretty(record)?.as_bytes())?;
    file.sync_all()?;
    fs::rename(&staged, &path)?;
    if let Some(parent) = path.parent() {
        File::open(parent)?.sync_all()?;
    }
    Ok(())
}

pub(super) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

pub(super) fn setting(key: &str) -> Result<Option<String>> {
    if let Some(value) = std::env::var_os(key).filter(|value| !value.is_empty()) {
        return Ok(Some(
            value
                .into_string()
                .map_err(|_| format!("{key} must be UTF-8"))?,
        ));
    }
    if key != "AC_OVERLORD" && !key.starts_with("AC_WORKER_") {
        return Ok(None);
    }
    let home = std::env::var("HOME").map_err(|_| "HOME is not set")?;
    let path = PathBuf::from(home).join(".config/agent-company/workspace.env");
    let text = match fs::read(&path) {
        Ok(bytes) if bytes.len() <= 1024 * 1024 => String::from_utf8(bytes).ok(),
        _ => None,
    };
    Ok(text
        .and_then(|text| environment_value(&text, key))
        .filter(|value| !value.is_empty()))
}

pub(super) fn plain_model(value: &str) -> bool {
    !value.is_empty()
        && value.trim() == value
        && !value.starts_with('-')
        && !value.chars().any(char::is_control)
        && value.len() <= 256
}

type Resolved = (
    Binding,
    Option<String>,
    Option<String>,
    Option<(String, String)>,
);

pub(super) fn resolve_binding(agent: &str, explicit: Option<&str>) -> Result<Resolved> {
    let worker = ac_agents::worker::worker(agent).ok_or("Unknown worker CLI")?;
    if !worker.turn_recipe() {
        return Err(format!("Turn mode has no recipe for {agent} in this first piece").into());
    }
    let lookup = |key: &str| setting(key);
    let binding = Binding::discover_with(agent, PROVIDER_KEYS, &lookup)?;
    let model = match explicit {
        Some(value) => Some(value.to_owned()),
        None => setting(&format!("AC_WORKER_MODEL_{}", agent.to_ascii_uppercase()))?,
    };
    if model.as_deref().is_some_and(|value| !plain_model(value)) {
        return Err(format!("Invalid model for {agent}").into());
    }
    let profile = binding.route().map(|route| route.profile.clone());
    binding.verify(PROVIDER_KEYS)?;
    let provider_key = binding.verified_provider_key(PROVIDER_KEYS)?;
    Ok((binding, profile, model, provider_key))
}

pub(super) fn task_thread<'a>(view: &'a Value, task: &str) -> Option<&'a Value> {
    view["threads"].as_array()?.iter().find(|thread| {
        thread["target"] == json!({"kind":"task","id":task}) || thread["id"] == json!(task)
    })
}

pub(super) fn comment_digest(comment: &Value) -> String {
    comment["amended"]["digest"]
        .as_str()
        .or_else(|| comment["source"]["snapshot"].as_str())
        .unwrap_or_default()
        .to_owned()
}

pub(super) fn thread_comments<'a>(view: &'a Value, task: &str) -> Vec<&'a Value> {
    let Some(thread) = task_thread(view, task) else {
        return Vec::new();
    };
    let id = thread["id"].as_str().unwrap_or(task);
    view["comments"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|comment| comment["thread"] == id)
        .collect()
}

pub(super) fn seed_seen(view: &Value, task: &str, name: &str) -> Value {
    let mut seen = serde_json::Map::new();
    for comment in thread_comments(view, task) {
        if comment["actor"] == name || comment["actor"] == "controller" {
            continue;
        }
        if let Some(id) = comment["id"].as_str() {
            seen.insert(id.to_owned(), json!(comment_digest(comment)));
        }
    }
    Value::Object(seen)
}

pub(super) fn pending_comments(
    view: &Value,
    task: &str,
    name: &str,
    seen: &Value,
    interrupted: bool,
) -> Vec<Value> {
    let mut pending = Vec::new();
    for comment in thread_comments(view, task) {
        if comment["actor"] == name || comment["actor"] == "controller" {
            continue;
        }
        let (Some(id), Some(actor)) = (comment["id"].as_str(), comment["actor"].as_str()) else {
            continue;
        };
        let digest = comment_digest(comment);
        if seen[id].as_str() == Some(digest.as_str()) {
            continue;
        }
        if !interrupted
            && comment["acknowledged_by"]
                .as_array()
                .is_some_and(|list| list.iter().any(|v| v == name))
        {
            continue;
        }
        pending.push(json!({
            "id": id, "actor": actor, "digest": digest,
            "body": comment["body"].as_str().unwrap_or_default()
        }));
    }
    pending
}

pub(super) fn wait_count(view: &Value, name: &str) -> usize {
    view["comments"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| {
            c["actor"] == name
                && c["body"]
                    .as_str()
                    .is_some_and(|body| body.starts_with("Waiting task:"))
        })
        .count()
}

pub(super) fn commit_acks(record: &mut Value, view: &Value, name: &str) {
    let Some(in_flight) = record["in_flight"].as_array() else {
        return;
    };
    let entries = in_flight.clone();
    for entry in entries {
        let (Some(id), Some(digest)) = (entry["id"].as_str(), entry["digest"].as_str()) else {
            continue;
        };
        let Some(comment) = view["comments"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|c| c["id"] == id)
        else {
            continue;
        };
        let acked = comment["acknowledged_by"]
            .as_array()
            .is_some_and(|list| list.iter().any(|v| v == name));
        if acked {
            record["seen"][id] = json!(digest);
        }
    }
}

fn git_line(dir: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git").arg("-C").arg(dir).args(args).output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

fn create_branch(repository: &Path, branch: &str) -> Result<()> {
    let existing = Command::new("git")
        .args(["-C", repository.to_str().unwrap_or_default()])
        .args(["rev-parse", "--verify", "--quiet"])
        .arg(format!("refs/heads/{branch}"))
        .output()?;
    if existing.status.success() {
        return Ok(());
    }
    let status = Command::new("git")
        .arg("-C")
        .arg(repository)
        .args(["branch", branch, "HEAD"])
        .status()?;
    if !status.success() {
        return Err(format!("Could not create worker branch {branch}").into());
    }
    Ok(())
}

pub(super) fn update_branch(record: &Value, tree: &Path) -> Result<()> {
    let (Some(repository), Some(branch)) =
        (record["repository"].as_str(), record["branch"].as_str())
    else {
        return Ok(());
    };
    let head = git_line(tree, &["rev-parse", "HEAD"])?;
    let old = git_line(
        Path::new(repository),
        &["rev-parse", &format!("refs/heads/{branch}")],
    )?;
    if head != old {
        let status = Command::new("git")
            .arg("-C")
            .arg(repository)
            .args(["branch", "-f", branch, &head])
            .status()?;
        if !status.success() {
            return Err(format!("Could not update worker branch {branch}").into());
        }
    }
    Ok(())
}

pub(super) fn slot_claim(ctx: &Ctx<'_>, record: &Value) -> Result<Option<Value>> {
    match reclaim::held(ctx.name) {
        Ok((token, tree, files, _)) => Ok(Some(json!({
            "token": token, "tree": tree, "files": files
        }))),
        Err(_) => {
            let repository = record["repository"]
                .as_str()
                .ok_or("Turn record has no repository")?;
            let branch = record["branch"]
                .as_str()
                .ok_or("Turn record has no branch")?;
            create_branch(Path::new(repository), branch)?;
            let claim = slots::claim(Path::new(repository), ctx.name, branch)?;
            let tree = PathBuf::from(claim["tree"].as_str().ok_or("Slot claim has no tree")?);
            let work = tree.join(".worker");
            fs::create_dir_all(work.join(".ac"))?;
            fs::write(work.join(".gitignore"), "*\n")?;
            Ok(Some(json!({
                "token": claim["token"], "tree": tree, "files": work.join(".ac")
            })))
        }
    }
}

pub(super) fn release_clean_slot(ctx: &Ctx<'_>, record: &Value) -> Result<bool> {
    let Ok((token, tree, _, _)) = reclaim::held(ctx.name) else {
        return Ok(false);
    };
    if !slots::uncommitted(&tree)?.is_empty() {
        return Ok(false);
    }
    update_branch(record, &tree)?;
    slots::release(&token, false)?;
    Ok(true)
}

fn parse_args(raw: &[&str]) -> Result<(PathBuf, String, PathBuf, String, String, Option<String>)> {
    if !(5..=6).contains(&raw.len()) {
        return Err("usage: ac worker turn STORE ENDPOINT KEY NAME TASK [AGENT[:MODEL]]".into());
    }
    let store = PathBuf::from(raw[0]);
    let endpoint = raw[1].to_owned();
    let key = PathBuf::from(raw[2]);
    let name = raw[3].to_owned();
    let task = raw[4].to_owned();
    validate_key(&name)?;
    validate_key(&task)?;
    let agent = raw.get(5).map(|s| (*s).to_owned());
    Ok((store, endpoint, key, name, task, agent))
}

pub(super) fn run(raw: &[&str]) -> Result<Value> {
    let (store, endpoint, key, name, task, agent_spec) = parse_args(raw)?;
    fs::create_dir_all(turn_dir(&store))?;
    let lock = lock_worker(&store, &name)?;
    let admin = store.join("administration.key");
    let acting = fs::read_to_string(&key)?
        .split_once(':')
        .map(|(session, _)| session.to_owned())
        .ok_or("KEY is not a session credential file")?;
    let ctx = Ctx {
        store: &store,
        endpoint: &endpoint,
        key: &key,
        admin,
        acting: &acting,
        name: &name,
    };
    if exists(&store, &name) {
        let mut record = load(&store, &name)?;
        if record["task"] != task {
            return Err("This turn worker belongs to another task".into());
        }
        return turn_run::drive(&ctx, &mut record, false, lock);
    }
    start_new(&ctx, &task, agent_spec.as_deref(), lock)
}

fn start_new(ctx: &Ctx<'_>, task: &str, agent_spec: Option<&str>, lock: File) -> Result<Value> {
    if reclaim::held(ctx.name).is_ok() {
        return Err(format!("Worker {} already holds a slot", ctx.name).into());
    }
    let default_agent = ac_agents::worker::turn_agent().name;
    let parsed = agent_spec.unwrap_or(default_agent);
    let (agent, explicit) = parsed
        .split_once(':')
        .map_or((parsed, None), |(a, m)| (a, Some(m)));
    let (binding, profile, model, _) = resolve_binding(agent, explicit)?;
    let view = ctx.view(task)?;
    if super::reclaim::named(&view["sessions"], "id", &json!(ctx.name)).is_some() {
        return Err(format!("Worker name {} is already registered", ctx.name).into());
    }
    let source = reclaim::source(&view, &json!(task))?;
    reclaim::conversation(&view, &json!(task), ctx.name)?;
    let slug = reclaim::repository(&view, &json!(task))?;
    let checkout = super::super::repositories::checkout(&slug).ok_or_else(|| {
        format!("This machine has no checkout for repository {slug}; map it in repositories.json")
    })?;
    let branch = format!("worker/{}", ctx.name);
    create_branch(&checkout, &branch)?;
    let claim = slots::claim(&checkout, ctx.name, &branch)?;
    let tree = PathBuf::from(claim["tree"].as_str().ok_or("Slot claim has no tree")?);
    let work = tree.join(".worker");
    fs::create_dir_all(work.join(".ac"))?;
    fs::write(work.join(".gitignore"), "*\n")?;
    let files = work.join(".ac");
    let now = now_ms();
    let mut record = json!({
        "name": ctx.name, "task": task, "agent": agent,
        "model": model, "profile": profile,
        "account_binding": binding,
        "repository": checkout, "branch": branch,
        "starter": ctx.acting,
        "provider_session": null, "turn": 0, "status": "starting",
        "pid": null, "start_ticks": null, "owner_pid": null, "owner_start": null,
        "in_flight": [],
        "seen": seed_seen(&view, task, ctx.name),
        "log": log_path(ctx.store, ctx.name),
        "created_at": now, "error": null,
        "source_present": !source.is_null(),
    });
    save(ctx.store, ctx.name, &record)?;
    let worker_record = json!({
        "task": task, "agent": agent, "mode": "turn", "turn": true,
        "request": format!("turn-{}", ctx.name)
    });
    fs::write(files.join("worker.json"), worker_record.to_string())?;
    turn_run::drive(ctx, &mut record, true, lock)
}

pub(super) fn pass(store: &Path, endpoint: &str, key: &Path, name: &str) -> Result<Value> {
    let lock = lock_worker(store, name)?;
    let admin = store.join("administration.key");
    let acting = fs::read_to_string(key)?
        .split_once(':')
        .map(|(session, _)| session.to_owned())
        .ok_or("KEY is not a session credential file")?;
    let ctx = Ctx {
        store,
        endpoint,
        key,
        admin,
        acting: &acting,
        name,
    };
    let mut record = load(store, name)?;
    turn_run::drive(&ctx, &mut record, false, lock)
}

pub(super) fn turn_seconds() -> u64 {
    1800
}
