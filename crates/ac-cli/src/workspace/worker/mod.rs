use super::{Result, client, credentials, delivery::overlord};
use crate::slots;
use generated::{Act, Facts};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub mod generated;

const HELP: &str = "usage: ac worker start STORE ENDPOINT NAME TASK AGENT TARGET
       ac worker pass STORE ENDPOINT NAME
       ac worker enter NAME

start, run in the repository, claims a work slot labelled NAME, records the start in its scratch
folder, asks the overlord daemon at AC_OVERLORD for a window in the slot beside pane TARGET, types
this program's path with `worker enter NAME` there, and waits up to 90 seconds to register NAME
with the agent's session id and grant it work on TASK alone. pass prints where the session stands
and does one thing: registers it, types the agent's exit text after its report, closes the pane,
or revokes the grant and releases a slot without uncommitted work. enter is the typed line: it
runs AGENT in the slot once, only in the recorded pane, and writes its exit status.
STORE is the workspace store whose key administers; ENDPOINT includes /agent-company.
Exit status: 0 success, 2 refused or unavailable; a failed start keeps its slot.";

fn held(name: &str) -> Result<(String, PathBuf, PathBuf, Value)> {
    let slots = slots::list()?;
    let mut all = slots["slots"].as_array().into_iter().flatten();
    let slot = all.find(|slot| slot["owner"] == name);
    let slot = slot.ok_or_else(|| format!("No work slot is held for worker {name}"))?;
    let tree = PathBuf::from(slot["tree"].as_str().unwrap_or_default());
    let scratch = tree.with_file_name("scratch");
    let record = serde_json::from_slice(&fs::read(scratch.join("worker.json"))?)?;
    let token = slot["token"].as_str().unwrap_or_default();
    Ok((token.into(), tree, scratch, record))
}

fn base() -> Result<String> {
    Ok(std::env::var("AC_OVERLORD")
        .map_err(|_| "Set AC_OVERLORD to the overlord daemon's address")?)
}

fn named<'a>(list: &'a Value, key: &str, id: &Value) -> Option<&'a Value> {
    list.as_array()?.iter().find(|item| item[key] == *id)
}

fn source(view: &Value, task: &Value) -> Result<Value> {
    let tasks = &view["journal"]["tasks"];
    let task = named(tasks, "id", task).ok_or("The workspace has no such task")?;
    let mission = named(&view["journal"]["missions"], "id", &task["mission"]);
    Ok(mission.ok_or("The task has no mission")?["revisions"]
        .as_array()
        .and_then(|revisions| revisions.last())
        .ok_or("The mission has no revision")?["source"]
        .clone())
}

fn start(store: &Path, endpoint: &str, [name, task, agent, target]: [&str; 4]) -> Result<Value> {
    crate::journal::store::validate_key(name)?;
    ac_agents::agent(agent).ok_or("AGENT is not a known agent")?;
    if held(name).is_ok() {
        return Err(format!("Worker {name} already holds a slot; follow it with pass").into());
    }
    let (base, admin) = (base()?, store.join("commander.key"));
    let view = client::json_call(endpoint, &admin, "state", None)?;
    source(&view, &json!(task))?;
    let claim = slots::claim(Path::new("."), name, "HEAD")?;
    let tree = fs::canonicalize(claim["tree"].as_str().unwrap_or_default())?;
    let (cwd, scratch) = (tree.to_string_lossy(), tree.with_file_name("scratch"));
    let (ac, key) = (
        std::env::current_exe()?,
        store.join(format!("credentials/{name}.key")),
    );
    let (ac, key, requests) = (ac.display(), key.display(), scratch.display());
    let prompt = format!(
        "You are worker session {name} of this repository's workspace, started for one task.\nRead AGENTS.md. Wait until the file {key} exists; it is your credential file.\nTake task {task}, do it, commit it on a new branch in this tree, and report it with evidence. When the task cannot be taken, say why and stop.\n`{ac} workspace show {endpoint} {key}` shows the task and its basis, `{ac} workspace describe take report` the request fields, and `{ac} workspace apply {endpoint} {key} REQUEST.json` sends one request. Write request files in {requests}.\n"
    );
    fs::write(scratch.join("prompt.txt"), prompt)?;
    let request = format!("acw-{:x}", std::time::UNIX_EPOCH.elapsed()?.as_nanos());
    let mut record = json!({"name":name,"host":overlord::host(&base)?,"task":task,"agent":agent,"request":request,"tree":cwd});
    let save = |record: &Value| fs::write(scratch.join("worker.json"), record.to_string());
    save(&record)?;
    let pane = overlord::create(&base, &request, target, &cwd)?;
    let listed = overlord::sessions(&base)?;
    let shell = |p: &&overlord::Pane| p.pane == pane && p.agent == "shell" && p.cwd == cwd;
    let Some(shell) = listed.iter().find(shell) else {
        return Err(format!("Overlord does not list pane {pane} as a shell in {cwd}; nothing was typed and the slot stays held").into());
    };
    record["pane"] = json!(pane);
    record["pid"] = json!(shell.pid);
    record["started"] = json!(shell.started);
    record["cwd"] = json!(shell.cwd);
    save(&record)?;
    let line = format!("{ac} worker enter {name}");
    if let Some(refusal) = overlord::keys(&base, &pane, None, &request, &line)? {
        return Err(format!("The enter line was not typed: {refusal}").into());
    }
    let end = Instant::now() + Duration::from_secs(90);
    loop {
        let standing = pass(store, endpoint, name, true)?;
        if standing["registered"] == true || standing["status"].is_string() || Instant::now() >= end
        {
            return Ok(standing);
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn pass(store: &Path, endpoint: &str, name: &str, starting: bool) -> Result<Value> {
    let (token, tree, scratch, record) = held(name)?;
    let (base, admin) = (base()?, store.join("commander.key"));
    let panes = overlord::sessions(&base)?;
    let mark = |file: &str| fs::read_to_string(scratch.join(file)).ok();
    let child = mark("agent");
    let same = |p: &&overlord::Pane| {
        let shell = json!(p.pid) == record["pid"] && json!(p.started) == record["started"];
        let agent =
            Some(p.pid.to_string()) == child && Some(p.started) >= record["started"].as_u64();
        json!(p.pane) == record["pane"] && (shell || agent)
    };
    let pane = panes.iter().find(same);
    let agent = pane.filter(|p| p.agent != "shell" && !p.state_approx);
    let certain = agent.and_then(|p| p.session_id.as_deref());
    let rested = agent.is_some_and(|p| p.state == "idle" && p.pending_questions == 0);
    let view = client::json_call(endpoint, &admin, "state", None)?;
    let grant = named(&view["grants"], "id", &json!(format!("{name}-grant")));
    let task = named(&view["journal"]["tasks"], "id", &record["task"]);
    let did =
        |list: &str, key: &str| task.is_some_and(|t| named(&t[list], key, &json!(name)).is_some());
    let (taken, reported) = (did("sorties", "owner"), did("reports", "actor"));
    let (entered, status, marked) = (mark("entered"), mark("status"), mark("exit"));
    let facts = Facts {
        gone: pane.is_none(),
        matching: pane.is_some_and(|p| json!(p.cwd) == record["cwd"]),
        marked: marked.is_some(),
        registered: grant.is_some(),
        certain: certain.is_some(),
        exited: status.is_some(),
        over: generated::over(
            taken,
            reported,
            rested && agent.is_some_and(|p| p.task["finished_at"].is_u64()),
        ),
        resting: rested,
        dirty: !slots::uncommitted(&tree)?.is_empty(),
    };
    let act = Some(generated::act(&facts)).filter(|act| !starting || *act == Act::Register);
    let act = act.unwrap_or(Act::Wait);
    let apply = |key: &str, command: Value| {
        let request = json!({"key":format!("{name}-{key}"),"command":command});
        client::json_call(endpoint, &admin, "commands", Some(&request))
    };
    let (id, mut typed) = (record["request"].as_str().unwrap_or_default(), Value::Null);
    match (act, record["pane"].as_str(), certain) {
        (Act::Register, _, Some(session)) => {
            apply(
                "register",
                json!({"operation":"register","session":name,"engine":record["agent"],"provider_session":session,"label":name}),
            )?;
            credentials::key(store, Some(name))?;
            let scope = json!({"kind":"target","key":format!("task:{}", record["task"].as_str().unwrap_or_default())});
            apply(
                "grant",
                json!({"operation":"grant","session":name,"scope":scope,"capabilities":["work"],"source":source(&view, &record["task"])?,"reason":"Started as a worker for this task"}),
            )?;
        }
        (Act::Exit, Some(pane), _) => {
            fs::File::create_new(scratch.join("exit"))?;
            let agent = ac_agents::agent(record["agent"].as_str().unwrap_or_default());
            let start = agent
                .ok_or("unknown agent")?
                .interactive(&[], Path::new(""));
            let exit = start.exit;
            let session = named(&view["sessions"], "id", &json!(name));
            let session = session.and_then(|s| s["provider_session"].as_str());
            if let Some(session) = session.filter(|_| certain.is_some()) {
                let refusal =
                    overlord::keys(&base, pane, Some(session), &format!("{id}-exit"), exit)?;
                typed = json!(refusal.unwrap_or_else(|| exit.into()));
            }
        }
        (Act::Close, Some(pane), _) => overlord::close(&base, pane)?,
        (Act::Release, ..) => {
            if grant.is_some_and(|grant| grant["revoked_at"].is_null()) {
                apply(
                    "revoke",
                    json!({"operation":"revoke","grant":format!("{name}-grant"),"reason":"The worker session ended"}),
                )?;
            }
            let _ = fs::remove_file(credentials::path(store, Some(name))?);
            slots::release(&token, false)?;
        }
        _ => {}
    }
    Ok(
        json!({"name":name,"task":record["task"],"pane":record["pane"],"pane_listed":pane.is_some(),"entered":entered.is_some(),"session":certain,"registered":facts.registered || act == Act::Register,"taken":taken,"reported":reported,"status":status,"exit_marked":facts.marked || act == Act::Exit,"typed":typed,"act":act}),
    )
}

fn enter(name: &str) -> Result<()> {
    let (_, tree, scratch, record) = held(name)?;
    if std::env::var("TMUX_PANE").ok().map(Value::from) != Some(record["pane"].clone()) {
        return Err(format!("Refused: this is not the pane recorded for worker {name}").into());
    }
    let agent = ac_agents::agent(record["agent"].as_str().unwrap_or_default());
    let agent = agent.ok_or("The start record names an unknown agent")?;
    std::env::set_current_dir(&tree)?;
    let mut mark = fs::File::create_new(scratch.join("entered"))
        .map_err(|error| format!("Refused: worker {name} was entered before ({error})"))?;
    write!(mark, "{}", std::process::id())?;
    let writable = [slots::shared(&tree)?.into(), scratch.clone()];
    let start = agent.interactive(&writable, &scratch.join("prompt.txt"));
    let mut command = std::process::Command::new(&start.argv[0]);
    let status = match command.args(&start.argv[1..]).spawn() {
        Ok(mut child) => {
            fs::write(scratch.join("agent"), child.id().to_string())?;
            let code = child.wait()?.code();
            code.map_or("signal".into(), |code| code.to_string())
        }
        Err(error) => format!("not started: {error}"),
    };
    Ok(fs::write(scratch.join("status"), status)?)
}

pub fn run(args: &[String]) -> Result<()> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let standing = match args.as_slice() {
        ["start", store, endpoint, name, task, agent, target] => {
            start(Path::new(store), endpoint, [name, task, agent, target])?
        }
        ["pass", store, endpoint, name] => pass(Path::new(store), endpoint, name, false)?,
        ["enter", name] => return enter(name),
        ["--help" | "-h"] => {
            println!("{HELP}");
            return Ok(());
        }
        _ => return Err(HELP.into()),
    };
    println!("{}", serde_json::to_string_pretty(&standing)?);
    Ok(())
}
