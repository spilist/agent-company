//! Keep the tracer's stdout pipe separate from both test streams inside the namespace.
use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

type Part = (std::ops::RangeInclusive<usize>, usize);

fn part(text: &str) -> Option<Part> {
    let (held, all) = text.split_once('/')?;
    let (first, last) = held.split_once('-').unwrap_or((held, held));
    let (first, last) = (first.parse().ok()?, last.parse().ok()?);
    let all = all.parse().ok()?;
    (0 < first && first <= last && last <= all).then_some((first..=last, all))
}

fn select<'a>(list: &'a str, (held, all): &Part) -> Vec<&'a str> {
    list.lines()
        .filter_map(|line| line.strip_suffix(": test"))
        .enumerate()
        .filter(|(at, _)| held.contains(&(at % all + 1)))
        .map(|(_, name)| name)
        .collect()
}

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1).peekable();
    let chosen = args
        .peek()
        .and_then(|arg| arg.to_str()?.strip_prefix("--part="))
        .map(|text| {
            part(text)
                .map(|part| (part, text.to_owned()))
                .ok_or_else(|| io::Error::other(format!("invalid part {text}")))
        })
        .transpose()?;
    if chosen.is_some() {
        args.next();
    }
    let program = args
        .next()
        .ok_or_else(|| io::Error::other("missing test program"))?;
    let mut command = Command::new(&program);
    command.args(args).stdout(io::stderr());
    if let Some((chosen, text)) = chosen {
        let listed = Command::new(&program)
            .args(["--list", "--format", "terse"])
            .stderr(Stdio::inherit())
            .output()?;
        if !listed.status.success() {
            return Err(io::Error::other("could not list the tests"));
        }
        let list = String::from_utf8(listed.stdout).map_err(io::Error::other)?;
        let names = select(&list, &chosen);
        eprintln!(
            "Part {text}: {} of {} tests",
            names.len(),
            select(&list, &(1..=1, 1)).len()
        );
        if names.is_empty() {
            return Ok(());
        }
        command.arg("--exact").args(names);
        return Err(command.exec());
    }
    let status = command.status()?;
    if leftovers() {
        return Err(io::Error::other(
            "processes still running after the test exited",
        ));
    }
    std::process::exit(status.code().unwrap_or(101))
}

fn leftovers() -> bool {
    let known = [1, std::process::id(), std::os::unix::process::parent_id()];
    let running = |entry: std::fs::DirEntry| {
        let pid = entry.file_name().to_str()?.parse::<u32>().ok()?;
        let stat = std::fs::read_to_string(entry.path().join("stat")).ok()?;
        let state = stat.rsplit_once(") ")?.1;
        (!known.contains(&pid) && !state.starts_with(['Z', 'X'])).then_some(())
    };
    let any = || {
        let mut entries = std::fs::read_dir("/proc").into_iter().flatten().flatten();
        entries.any(|entry| running(entry).is_some())
    };
    let until = Instant::now() + Duration::from_secs(3);
    while any() {
        if Instant::now() > until {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn parts_hold_every_test_once_and_an_unknown_part_is_refused() {
    let list = "b: test\na::c: test\nspeed: benchmark\n\nd: test\ne: test\n";
    let chosen = |text: &str| select(list, &part(text).unwrap());
    for parts in [
        ["1/3", "2/3", "3/3"].as_slice(),
        &["1-3/7", "4-7/7"],
        &["1-2/3", "3/3"],
    ] {
        let mut all: Vec<_> = parts.iter().flat_map(|text| chosen(text)).collect();
        all.sort_unstable();
        assert_eq!(all, ["a::c", "b", "d", "e"], "{parts:?}");
    }
    assert_eq!(chosen("1/3"), ["b", "e"]);
    assert!(chosen("5/5").is_empty());
    for bad in [
        "", "0/3", "4/3", "1", "1/0", "a/3", "2-1/3", "1-4/3", "0-1/3",
    ] {
        assert_eq!(part(bad), None, "{bad}");
    }
}
