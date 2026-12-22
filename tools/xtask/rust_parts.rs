use super::{
    Command, Result, env, hook, isolation, main_receiver, overlord, phase, run, rust_suite,
    together,
};

const PARTS: u64 = 3;

fn part(text: &str) -> Result<u64> {
    text.parse()
        .ok()
        .filter(|part| (1..=PARTS).contains(part))
        .ok_or_else(|| format!("Rust part {text:?} is not one of {PARTS}").into())
}

fn tests(hosted: bool, parts: &str) -> Result<Command> {
    let helper = env::current_dir()?.join("target/test-output");
    let helper = helper.to_str().ok_or("Invalid checkout path")?;
    rust_suite(hosted, &[helper, &format!("--part={parts}")])
}

fn halves(threads: u64) -> [(String, u64); 2] {
    let half = threads / 2;
    [(1, half), (half + 1, threads)]
        .map(|(first, last)| (format!("{first}-{last}/{threads}"), last - first + 1))
}

pub fn local(threads: u64) -> Result {
    let [first, second] = halves(threads).map(|(parts, threads)| {
        move || run(tests(false, &parts)?.env("RUST_TEST_THREADS", threads.to_string()))
    });
    together(first, second)
}

pub fn verify() -> Result {
    let part = part(&env::var("CI_RUST_PART").unwrap_or_default())?;
    let rust = || {
        phase("Rust tests", || {
            run(&mut tests(true, &format!("{part}/{PARTS}"))?)
        })
    };
    if part > 1 {
        return rust();
    }
    phase("Isolation setup", || isolation(true))?;
    main_receiver::cases()?;
    phase("Hook tests", || hook::test(true))?;
    // Separate Cargo workspaces. Only the ignored seat tests below need both builds.
    together(rust, || phase("Native daemon", || overlord::prepare(true)))?;
    phase("Native worker observers", || overlord::observers(true))
}

pub fn cases() -> Result {
    let workflow = super::fs::read_to_string(".github/workflows/verify.yml")?;
    let parts: Vec<_> = (1..=PARTS).map(|part| part.to_string()).collect();
    assert_eq!(
        workflow
            .matches(&format!("part: [{}]", parts.join(", ")))
            .count(),
        1,
        "verify.yml must start each of the {PARTS} Rust parts"
    );
    assert!(workflow.contains("CI_RUST_PART: ${{ matrix.part }}"));
    assert!(parts.iter().all(|text| part(text).is_ok()));
    for bad in ["", "0", "all", &(PARTS + 1).to_string()] {
        assert!(part(bad).is_err(), "{bad}");
    }
    assert_eq!(halves(7), [("1-3/7".into(), 3), ("4-7/7".into(), 4)]);
    assert_eq!(halves(12), [("1-6/12".into(), 6), ("7-12/12".into(), 6)]);
    Ok(())
}

pub fn jobs() -> impl Iterator<Item = String> {
    (1..=PARTS).map(|part| format!("rust ({part})"))
}
