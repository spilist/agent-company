use super::{
    Result,
    landing::{checks, external_pulls, manual, retire, screens},
    store, worker,
};
use std::path::Path;

pub fn check(args: &[String]) -> Option<Result<bool>> {
    let [command, store, flag] = args else {
        return None;
    };
    (command == "integrations" && flag == "--check").then(|| retire::check(Path::new(store)))
}

pub fn run(args: &[String]) -> Result<()> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let standing = match args.as_slice() {
        ["review", pr, head] => manual::review(pr.parse()?, head)?,
        ["screens", merge] => screens::capture(merge, store::STAGE)?,
        ["land", endpoint, key, task, pr, mode, options @ ..] => {
            manual::land(endpoint, Path::new(key), task, pr.parse()?, mode, options)?
        }
        ["merged"] => manual::merged()?,
        ["integrations", store] => retire::integrations(Path::new(store))?,
        ["external-pulls", store, valid_seconds, reporter] => {
            external_pulls::refresh(Path::new(store), valid_seconds.parse()?, reporter)?
        }
        _ => return worker::commands::run(&args, checks::load, store::seat_view_in),
    };
    println!("{}", serde_json::to_string_pretty(&standing)?);
    Ok(())
}
