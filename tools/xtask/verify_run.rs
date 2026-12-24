use super::{
    Result, ac, ci, clean_tree, clippy, command, context_with, docs, document_checks, env, formal,
    format_rust, generated, hook, isolation, main_receiver, overlap::all, overlord, passed, phase,
    pins, prepare, reuse, run, rust_parts, rust_tests, structural_checks, suites, web,
};
use std::{fs, path::Path, process::Stdio, time::Instant};

pub(super) fn record_duration(dir: &Path, tree: &str, millis: u128) -> Result {
    if passed::counts().reused > 0 {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    let file = tempfile::NamedTempFile::new_in(dir)?;
    fs::write(file.path(), format!("{tree} {millis}"))?;
    file.persist(dir.join(&tree[..2]))?;
    Ok(())
}

#[allow(dead_code)]
pub(super) struct Single {
    _file: fs::File,
}

#[allow(dead_code)]
impl Single {
    pub(super) fn acquire() -> Result<(Self, f64)> {
        let dir = std::env::temp_dir().join("agent-company-verify");
        fs::create_dir_all(&dir)?;
        let file = fs::File::options()
            .create(true)
            .append(true)
            .open(dir.join("machine.lock"))?;
        let start = Instant::now();
        file.lock()?;
        Ok((Self { _file: file }, start.elapsed().as_secs_f64()))
    }
}

pub(super) fn record_marker(
    tree: &Option<String>,
    slot: bool,
    elapsed: u128,
    before: Option<String>,
    scope: &str,
) -> Result {
    if passed::counts().doubted > 0 {
        eprintln!("This tree is not kept as passing: a model failed on it before it passed");
        return Ok(());
    }
    if let Some(tree) = tree
        && clean_tree().as_ref() == Some(tree)
        && let Err(error) = super::reuse::record(tree, slot, elapsed, before, scope)
    {
        eprintln!("Local verification reuse marker unavailable: {error}");
    }
    Ok(())
}

pub(super) fn documents_pass(tree: &Option<String>, slot: bool, files: &[String]) -> Result {
    let start = Instant::now();
    let before = super::reuse::begin(tree, slot, super::docscope::DOCS_SCOPE)?;
    super::reuse::judged(tree, super::docscope::verify_docs_only)?;
    if let Some(tree) = tree
        && clean_tree().as_ref() != Some(tree)
    {
        return Err("Working tree changed during verification".into());
    }
    let elapsed = start.elapsed().as_millis();
    record_marker(tree, slot, elapsed, before, super::docscope::DOCS_SCOPE)?;
    eprintln!(
        "Passed {} for {} ({} changed files); tree {}",
        super::docscope::DOCS_SCOPE,
        files.join(", "),
        files.len(),
        tree.as_deref().unwrap_or("dirty")
    );
    Ok(())
}

static VERIFY_LEASE_FD: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

pub(super) fn set_lease_fd(fd: i32) {
    VERIFY_LEASE_FD.store(fd, std::sync::atomic::Ordering::Relaxed);
}

pub(super) fn lease_fd() -> i32 {
    VERIFY_LEASE_FD.load(std::sync::atomic::Ordering::Relaxed)
}

pub(super) fn suite_budget() -> (bool, usize) {
    let cpus = std::thread::available_parallelism().map_or(0, |n| n.get() as u64);
    let threads = generated::parallel_rust(cpus);
    let set = env::var("RUST_TEST_THREADS").ok();
    if generated::overlap_suites(set.is_some(), threads) {
        let workers = threads + generated::browser_workers();
        return (true, workers as usize * suites::SHARES);
    }
    (false, set.and_then(|n| n.parse().ok()).unwrap_or(6))
}

fn described(binary: &str, hosted: bool) -> Result {
    run(command(binary)
        .args(["company", "describe", "--json"])
        .stdout(Stdio::null()))?;
    phase("Structural checks", || structural_checks(hosted))
}

pub(super) fn verify_docs(hosted: bool) -> Result {
    let binary = phase("Documentation", docs)?;
    described(&binary, hosted)
}

fn prepared(overlap: bool) -> Result<(String, Vec<rust_parts::Built>)> {
    let (mut binary, mut built) = (String::new(), Vec::new());
    let builds = || {
        binary = phase("ac binary", ac)?;
        let tests = || {
            if cfg!(target_os = "linux") {
                built = rust_parts::built()?;
            }
            Ok(())
        };
        let documents = || {
            phase("Documentation", || document_checks(&binary))?;
            described(&binary, false)
        };
        let web = || web::builds(&binary);
        all(
            overlap,
            vec![Box::new(tests), Box::new(documents), Box::new(web)],
        )
    };
    let proofs = || {
        phase("Lean", formal::build)?;
        phase("Generated freshness", || formal::each("check-generated"))
    };
    all(overlap, vec![Box::new(builds), Box::new(proofs)])?;
    Ok((binary, built))
}

fn tested(overlap: bool, budget: usize, binary: &str, built: Vec<rust_parts::Built>) -> Result {
    let tests = || {
        if cfg!(target_os = "linux") {
            return rust_parts::local(budget, built, &[]);
        }
        phase("Rust tests", || rust_tests(&[]))?;
        web::playwright(false)
    };
    let daemon = || {
        phase("Native daemon", || overlord::prepare(false))?;
        phase("Native worker observers", || overlord::observers(false))
    };
    let checks = || {
        phase("CI plan self-test", ci::local_cases)?;
        main_receiver::cases()?;
        phase("Hook tests", || hook::test(false))?;
        phase("Web lint and check", || web::lints(binary))?;
        phase("Context hook", || context_with(binary))?;
        phase("Clippy", clippy)
    };
    all(
        overlap && cfg!(target_os = "linux"),
        vec![Box::new(tests), Box::new(daemon), Box::new(checks)],
    )
}

pub(super) fn verify_local() -> Result {
    let slot = super::slot()?;
    if slot {
        prepare::own_tools()?;
        prepare::tools_share()?;
    }
    phase("Isolation", || isolation(false))?;
    phase("Rust format", format_rust)?;
    phase("Doctor", pins::doctor)?;
    if slot {
        phase("Web dependencies", prepare::web)?;
    }
    let (overlap, budget) = suite_budget();
    // TLC reads checked-in models and has private scratch space per JVM.
    let models = || phase("TLC models and broken variants", || formal::models(true));
    let rest = || {
        let (binary, built) = prepared(overlap)?;
        tested(overlap, budget, &binary, built)
    };
    all(overlap, vec![Box::new(rest), Box::new(models)])?;
    if !cfg!(target_os = "linux") {
        eprintln!("Passed {}", reuse::full_scope());
    }
    Ok(())
}
