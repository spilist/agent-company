mod worker_process;
mod worker_release;
mod worker_schedule;
mod worker_state;

use serde_json::Value;
use std::{
    collections::BTreeSet,
    env, fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};
use worker_process::Result;

struct ToolRun {
    line: String,
    status: String,
    deferred: bool,
}

enum PersonalPi {
    Ready(PathBuf),
    Deferred(&'static str),
}

fn personal_pi(worker: &Path) -> PersonalPi {
    let Some(value) = env::var_os("AC_PERSONAL_PI") else {
        return PersonalPi::Deferred("AC_PERSONAL_PI is not set");
    };
    let path = PathBuf::from(value);
    if !path.is_absolute() {
        return PersonalPi::Deferred("AC_PERSONAL_PI is not absolute");
    }
    let Ok(link) = fs::symlink_metadata(&path) else {
        return PersonalPi::Deferred("AC_PERSONAL_PI cannot be inspected");
    };
    if !link.file_type().is_symlink() {
        return PersonalPi::Deferred("AC_PERSONAL_PI is not a symlink");
    }
    let Ok(personal) = fs::metadata(&path) else {
        return PersonalPi::Deferred("AC_PERSONAL_PI cannot be inspected");
    };
    let Ok(worker_meta) = fs::metadata(worker) else {
        return PersonalPi::Deferred("worker Pi cannot be inspected");
    };
    if !personal.is_file() {
        return PersonalPi::Deferred("AC_PERSONAL_PI is not a file");
    }
    if personal.dev() == worker_meta.dev() && personal.ino() == worker_meta.ino() {
        return PersonalPi::Deferred("personal and worker Pi are one installation");
    }
    if let (Some(personal_package), Some(worker_package)) = (
        worker_release::package_root(&path),
        worker_release::package_root(worker),
    ) && personal_package == worker_package
    {
        return PersonalPi::Deferred("personal and worker Pi share one package");
    }
    PersonalPi::Ready(path)
}

fn deferred_pi(reason: &str) -> ToolRun {
    ToolRun {
        line: format!("pi deferred-unclear {reason}"),
        status: "deferred-unclear".to_string(),
        deferred: true,
    }
}

fn credit_observed(survey: &Value) -> bool {
    let snapshot = &survey["agents"]["pi"]["credits"]["snapshot"];
    snapshot["currency"].is_string()
        && snapshot["available_balance_micros"].is_i64()
        && snapshot["model_credits"].is_array()
        && snapshot["key_status"].is_string()
}

fn recognized(survey: &Value, name: &str) -> bool {
    let reading = &survey["agents"][name];
    reading["configured"] == true && reading["profile"] == "recognized"
}

fn outcome(ok: bool, deferred: bool) -> Result<ExitCode> {
    match (ok, deferred) {
        (false, _) => Err("worker update needs attention".to_string()),
        (true, true) => Ok(ExitCode::from(75)),
        (true, false) => Ok(ExitCode::SUCCESS),
    }
}

fn check_tool(name: &str, worker: &Path) -> Result<ToolRun> {
    if name == "pi" {
        let personal = match personal_pi(worker) {
            PersonalPi::Ready(path) => path,
            PersonalPi::Deferred(reason) => return Ok(deferred_pi(reason)),
        };
        if let Err(reason) = worker_release::check_layout(&personal) {
            return Ok(deferred_pi(reason));
        }
        let before = worker_process::version(&personal)?;
        let active = worker_process::version(worker)?;
        return Ok(ToolRun {
            line: format!("pi checked before={before} after={before} worker={active}"),
            status: "checked".to_string(),
            deferred: false,
        });
    }
    let before = worker_process::version(worker)?;
    Ok(ToolRun {
        line: format!("{name} checked before={before} after={before} worker={before}"),
        status: "checked".to_string(),
        deferred: false,
    })
}

fn update_pi(worker: &Path) -> Result<ToolRun> {
    let personal = match personal_pi(worker) {
        PersonalPi::Ready(path) => path,
        PersonalPi::Deferred(reason) => return Ok(deferred_pi(reason)),
    };
    let before = worker_process::version(&personal)?;
    let worker_before = worker_process::version(worker)?;
    let (_, personal_busy) = worker_process::pi_state()?;
    if personal_busy {
        return Ok(ToolRun {
            line: format!("pi deferred-busy before={before} after={before} worker={worker_before}"),
            status: "deferred-busy".to_string(),
            deferred: true,
        });
    }
    let update = worker_release::update(&personal, worker)?;
    let worker_after = worker_process::version(worker)?;
    if worker_after != worker_before {
        return Err("worker Pi changed during personal update".to_string());
    }
    if update.action == "updated" {
        let (_, busy) = worker_process::pi_state()?;
        if !busy {
            let _ = worker_release::cleanup(&personal)?;
        }
    }
    let deferred = matches!(
        update.action,
        "deferred-busy" | "deferred-full" | "deferred-unclear"
    );
    Ok(ToolRun {
        line: format!(
            "pi {} before={} after={} worker={worker_after}",
            update.action, update.before, update.after
        ),
        status: update.action.to_string(),
        deferred,
    })
}

fn update_shared(name: &str, worker: &Path) -> Result<ToolRun> {
    let before = worker_process::version(worker)?;
    if worker_process::running(name)? {
        return Ok(ToolRun {
            line: format!("{name} deferred-busy before={before} after={before} worker={before}"),
            status: "deferred-busy".to_string(),
            deferred: true,
        });
    }
    let mut command = Command::new(worker);
    command.arg("update");
    worker_process::output(&mut command).map_err(|_| "CLI update failed".to_string())?;
    let after = worker_process::version(worker)?;
    let action = if after == before {
        "up-to-date"
    } else {
        "updated"
    };
    Ok(ToolRun {
        line: format!("{name} {action} before={before} after={after} worker={after}"),
        status: action.to_string(),
        deferred: false,
    })
}

fn update_tool(name: &str, check: bool) -> Result<ToolRun> {
    let worker = worker_process::executable(name)?;
    if check {
        return check_tool(name, &worker);
    }
    if name == "pi" {
        update_pi(&worker)
    } else {
        update_shared(name, &worker)
    }
}

fn survey(ac: &Path) -> Result<Value> {
    let bytes = worker_process::output(Command::new(ac).args(["worker", "survey"]))?;
    serde_json::from_slice(&bytes).map_err(|_| "invalid worker survey".to_string())
}

fn run() -> Result<ExitCode> {
    let mut args = env::args().skip(1).peekable();
    let check = args.next_if_eq("--check").is_some();
    let schedule = !check && args.next_if_eq("--schedule").is_some();
    let schedule_os = if schedule && args.next_if_eq("--os").is_some() {
        Some(args.next().ok_or_else(|| {
            "usage: worker-update --schedule --os linux|macos /path/to/ac [pi] [agy] [codex]"
                .to_string()
        })?)
    } else {
        None
    };
    let ac = PathBuf::from(
        args.next()
            .ok_or_else(|| "provide the worker's ac executable".to_string())?,
    );
    let names: Vec<_> = args.collect();
    if !ac.is_absolute()
        || !ac.is_file()
        || names.is_empty()
        || names.iter().enumerate().any(|(index, name)| {
            !matches!(name.as_str(), "pi" | "agy" | "codex") || names[..index].contains(name)
        })
    {
        return Err(
            "usage: worker-update [--check|--schedule [--os linux|macos]] /path/to/ac [pi] [agy] [codex]".to_string(),
        );
    }
    if schedule {
        worker_schedule::print_for(
            schedule_os.as_deref().unwrap_or(env::consts::OS),
            &ac,
            &names,
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    let state_file = worker_state::path()?;
    let mut state = if check {
        worker_state::State::default()
    } else {
        worker_state::load(&state_file)?
    };
    let interval = worker_state::interval_secs()?;
    let now = worker_state::now();
    let due_names: Vec<&String> = names
        .iter()
        .filter(|name| {
            check
                || state.retry_pending.contains(*name)
                || state.last_success_at.get(*name).copied().unwrap_or(0) == 0
                || now.saturating_sub(state.last_success_at.get(*name).copied().unwrap_or(0))
                    >= interval
        })
        .collect();
    if due_names.is_empty() {
        let remaining = names
            .iter()
            .map(|name| {
                let last = state.last_success_at.get(name).copied().unwrap_or(0);
                interval.saturating_sub(now.saturating_sub(last))
            })
            .min()
            .unwrap_or(0);
        println!("worker updates not due next_in_secs={remaining}");
    }
    let mut ok = true;
    let mut deferred = false;
    let mut runs = Vec::new();
    let mut bad = BTreeSet::new();
    for name in due_names {
        match update_tool(name, check) {
            Ok(run) => {
                println!("{}", run.line);
                deferred |= run.deferred;
                runs.push((name.clone(), run.status, run.deferred));
            }
            Err(error) => {
                eprintln!("{name} {error}");
                ok = false;
                bad.insert(name.clone());
                runs.push((name.clone(), "failed".to_string(), false));
            }
        }
    }
    match survey(&ac) {
        Ok(survey) => {
            for name in &names {
                let ready = recognized(&survey, name);
                println!("{name} recognized={ready}");
                if !ready {
                    ok = false;
                    bad.insert(name.clone());
                }
                if name == "pi" && !credit_observed(&survey) {
                    eprintln!("pi missing credit observation, check the peer build and provider");
                    ok = false;
                    bad.insert(name.clone());
                }
            }
        }
        Err(error) => {
            eprintln!("survey {error}");
            ok = false;
            bad.extend(names.iter().cloned());
        }
    }
    if !check {
        for (name, status, was_deferred) in &runs {
            state.last_status.insert(name.clone(), status.clone());
            if *was_deferred {
                *state.deferrals.entry(name.clone()).or_insert(0) += 1;
            }
        }
        for name in &names {
            let attempted = runs.iter().any(|(run, _, _)| run == name);
            let was_deferred = runs.iter().any(|(run, _, wait)| run == name && *wait);
            if bad.contains(name) || was_deferred {
                state.retry_pending.insert(name.clone());
            } else if attempted {
                state.last_success_at.insert(name.clone(), now);
                state.retry_pending.remove(name);
            }
        }
        if (!runs.is_empty() || !bad.is_empty())
            && let Err(error) = worker_state::save(&state_file, &state)
        {
            eprintln!("state {error}");
            ok = false;
        }
        for (name, _, was_deferred) in &runs {
            if *was_deferred {
                println!(
                    "{name} deferrals={}",
                    state.deferrals.get(name).copied().unwrap_or(0)
                );
            }
        }
    }
    outcome(ok, deferred)
}

fn main() -> ExitCode {
    match run() {
        Ok(status) => status,
        Err(reason) => {
            eprintln!("{reason}");
            ExitCode::FAILURE
        }
    }
}

#[test]
fn busy_is_distinct_from_completion_and_cannot_mask_failure() {
    assert_eq!(outcome(true, true), Ok(ExitCode::from(75)));
    assert_eq!(outcome(true, false), Ok(ExitCode::SUCCESS));
    assert!(outcome(false, true).is_err());
    assert!(outcome(false, false).is_err());
}

#[test]
fn installed_but_unrecognized_is_a_failure() {
    let survey = serde_json::json!({"agents":{
        "pi":{"configured":true,"profile":"unverified"},
        "agy":{"configured":true,"profile":"recognized"},
        "codex":{"configured":false,"profile":"recognized"}
    }});
    assert!(recognized(&survey, "agy"));
    assert!(!recognized(&survey, "pi"));
    assert!(!recognized(&survey, "codex"));
    assert!(!recognized(&Value::Null, "agy"));
}
