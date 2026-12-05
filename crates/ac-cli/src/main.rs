use ac_cli::{conversations, docs, issues};
use std::{env, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(valid) => ExitCode::from(u8::from(!valid)),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let usage = "usage: ac docs check [--json] [FILE_OR_DIRECTORY ...]";
    if args == ["--help"] || args == ["-h"] {
        println!("{usage}\n{}\n{}", conversations::USAGE, issues::USAGE);
        return Ok(true);
    }
    if args.first().is_some_and(|arg| arg == "conversations") {
        return conversations::run(&args[1..])
            .map(|()| true)
            .map_err(|error| error.to_string());
    }
    if args.first().is_some_and(|arg| arg == "issues") {
        return issues::run(&args[1..]).map_err(|error| error.to_string());
    }
    if args.len() < 2 || args[0] != "docs" || args[1] != "check" {
        return Err(usage.into());
    }
    let mut json = false;
    let mut paths = Vec::new();
    for arg in &args[2..] {
        if arg == "--json" {
            json = true;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option: {arg}\n{usage}"));
        } else {
            paths.push(PathBuf::from(arg));
        }
    }
    if paths.is_empty() {
        paths.push(PathBuf::from("docs/adr"));
    }
    let reports = docs::check_paths(&paths).map_err(|error| error.to_string())?;
    let valid = reports.iter().all(|report| report.errors.is_empty());
    if json {
        println!("{}", serde_json::to_string_pretty(&reports).unwrap());
    } else {
        for report in &reports {
            for error in &report.errors {
                println!(
                    "{} [{}] {}",
                    report.path.display(),
                    error.rule,
                    error.message
                );
            }
        }
        if valid {
            println!("{} documents passed", reports.len());
        }
    }
    Ok(valid)
}
