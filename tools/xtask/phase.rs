//! Record elapsed verification phases at the same boundary that runs them.
use super::Result;
use std::{
    env,
    fmt::Write as _,
    fs,
    io::Write as _,
    sync::{Mutex, OnceLock},
    time::Instant,
};

struct Phase {
    name: &'static str,
    start_ms: u128,
    elapsed_ms: u128,
    passed: bool,
}

static START: OnceLock<Instant> = OnceLock::new();
static PHASES: Mutex<Vec<Phase>> = Mutex::new(Vec::new());

fn origin() -> &'static Instant {
    START.get_or_init(Instant::now)
}

pub(super) fn phase<T>(name: &'static str, f: impl FnOnce() -> Result<T>) -> Result<T> {
    let start_ms = origin().elapsed().as_millis();
    let start = Instant::now();
    eprintln!("== {name} ==");
    let result = f();
    let elapsed = start.elapsed();
    eprintln!("{name} took {:.2}s", elapsed.as_secs_f64());
    PHASES.lock().unwrap().push(Phase {
        name,
        start_ms,
        elapsed_ms: elapsed.as_millis(),
        passed: result.is_ok(),
    });
    result
}

fn seconds(millis: u128) -> String {
    format!("{:.2}", millis as f64 / 1000.0)
}

fn render(phases: &mut [Phase], elapsed_ms: u128, passed: bool) -> String {
    phases.sort_by_key(|phase| (phase.start_ms, phase.name));
    let mut report = format!(
        "\n### Verification timing: {} in {} s\n\n| Phase | Started (s) | Elapsed (s) | Result | Timeline |\n| --- | ---: | ---: | --- | --- |\n",
        if passed { "passed" } else { "failed" },
        seconds(elapsed_ms)
    );
    for phase in phases {
        let bar = timeline(phase, elapsed_ms);
        writeln!(
            report,
            "| {} | {} | {} | {} | `{bar}` |",
            phase.name,
            seconds(phase.start_ms),
            seconds(phase.elapsed_ms),
            if phase.passed { "pass" } else { "fail" },
        )
        .unwrap();
    }
    report.push_str(
        "\nTimings are relative to this command. Nested or concurrent phases are not additive.\n",
    );
    report
}

fn timeline(phase: &Phase, elapsed_ms: u128) -> String {
    const WIDTH: u128 = 22;
    let total = elapsed_ms.max(1);
    let start = (phase.start_ms * WIDTH / total).min(WIDTH - 1);
    let end = ((phase.start_ms + phase.elapsed_ms) * WIDTH)
        .div_ceil(total)
        .clamp(start + 1, WIDTH);
    format!(
        "{}{}{}",
        "·".repeat(start as usize),
        "█".repeat((end - start) as usize),
        "·".repeat((WIDTH - end) as usize)
    )
}

pub(super) fn report(f: impl FnOnce() -> Result) -> Result {
    origin();
    let result = f();
    let elapsed_ms = origin().elapsed().as_millis();
    let mut phases = std::mem::take(&mut *PHASES.lock().unwrap());
    if phases.is_empty() {
        return result;
    }
    let report = render(&mut phases, elapsed_ms, result.is_ok());
    eprint!("{report}");
    if let Some(path) = env::var_os("GITHUB_STEP_SUMMARY")
        && let Err(error) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut file| file.write_all(report.as_bytes()))
    {
        eprintln!("Could not record verification timing: {error}");
    }
    result
}

pub(super) fn cases() -> Result {
    let mut phases = [
        Phase {
            name: "Parallel",
            start_ms: 1_000,
            elapsed_ms: 8_000,
            passed: false,
        },
        Phase {
            name: "Primary",
            start_ms: 0,
            elapsed_ms: 10_000,
            passed: true,
        },
    ];
    let report = render(&mut phases, 10_000, false);
    assert!(report.contains("failed in 10.00 s"));
    assert!(report.contains("| Parallel | 1.00 | 8.00 | fail |"));
    assert!(report.find("| Primary |") < report.find("| Parallel |"));
    assert_eq!(timeline(&phases[0], 10_000).chars().count(), 22);
    assert_eq!(
        timeline(&phases[0], 10_000)
            .chars()
            .filter(|c| *c == '█')
            .count(),
        22
    );
    assert!(report.contains("not additive"));
    Ok(())
}
