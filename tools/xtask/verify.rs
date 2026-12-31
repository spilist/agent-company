use super::checks::{clippy, context_with, docs, document_checks, format_rust, structural_checks};
use super::launch::{isolation, rust_tests};
use super::overlap::all;
use super::phase::phase;
use super::process::{Result, ac, clean_tree, command, git, run, slot};
use super::{
    ci, cycles, formal, generated, hook, lanes, main_receiver, overlap, overlord, passed, pins,
    platform, prepare, reuse, rust_parts, scope, suites, web,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Instant,
};

fn record_duration(dir: &Path, tree: &str, millis: u128) -> Result {
    if passed::counts().reused > 0 {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    let file = tempfile::NamedTempFile::new_in(dir)?;
    fs::write(file.path(), format!("{tree} {millis}"))?;
    file.persist(dir.join(&tree[..2]))?;
    Ok(())
}

fn record_marker(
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
        && let Err(error) = reuse::record(tree, slot, elapsed, before, scope)
    {
        eprintln!("Local verification reuse marker unavailable: {error}");
    }
    Ok(())
}

fn documents_pass(tree: &Option<String>, slot: bool, files: &[String]) -> Result {
    let start = Instant::now();
    let before = reuse::begin(tree, slot, scope::DOCS_SCOPE)?;
    reuse::judged(tree, verify_docs_only)?;
    if let Some(tree) = tree
        && clean_tree().as_ref() != Some(tree)
    {
        return Err("Working tree changed during verification".into());
    }
    let elapsed = start.elapsed().as_millis();
    record_marker(tree, slot, elapsed, before, scope::DOCS_SCOPE)?;
    eprintln!(
        "Passed {} for {} ({} changed files); tree {}",
        scope::DOCS_SCOPE,
        files.join(", "),
        files.len(),
        tree.as_deref().unwrap_or("dirty")
    );
    Ok(())
}

pub(super) fn suite_budget() -> (bool, usize) {
    plan_suites(
        suites::cpus(),
        env::var("RUST_TEST_THREADS").ok().as_deref(),
    )
}

pub(super) fn plan_suites(cpus: usize, set: Option<&str>) -> (bool, usize) {
    let capacity = cpus * suites::SHARES;
    if generated::overlap_suites(set.is_some(), cpus as u64) {
        return (true, capacity);
    }
    let requested = set.and_then(|n| n.parse().ok()).unwrap_or(6);
    (false, requested.clamp(1, capacity))
}

fn described(binary: &str, hosted: bool) -> Result {
    run(command(binary)
        .args(["company", "describe", "--json"])
        .stdout(Stdio::null()))?;
    phase("Structural checks", || structural_checks(hosted))
}

fn verify_docs_only() -> Result {
    if slot()? {
        prepare::own_tools()?;
        prepare::tools_share()?;
    }
    pins::docs_versions()?;
    verify_docs(false)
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
        let web = || web::builds();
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
        web::playwright(None)
    };
    let daemon = || {
        phase("Native daemon", || overlord::prepare(false))?;
        phase("Native worker observers", overlord::observers)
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
        vec![
            Box::new(tests),
            Box::new(daemon),
            Box::new(checks),
            Box::new(cycles::check),
        ],
    )
}

fn verify_local() -> Result {
    let slot = slot()?;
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

pub fn local() -> Result {
    let tree = clean_tree();
    let slot = slot()?;
    let documents = scope::local(Path::new("."), tree.is_some())?;
    let scope = if documents.is_some() {
        scope::DOCS_SCOPE
    } else {
        reuse::full_scope()
    };
    if reuse::skip_if_reused(&tree, slot, scope)? {
        return Ok(());
    }
    if let Some(docs) = documents {
        return documents_pass(&tree, slot, &docs.files);
    }
    let _lease = lanes::reserve()?;
    if tree.is_some() && tree != clean_tree() {
        return Err("Working tree changed while waiting for verification".into());
    }
    if reuse::skip_if_reused(&tree, slot, reuse::full_scope())? {
        return Ok(());
    }
    let start = Instant::now();
    let before = reuse::begin(&tree, slot, reuse::full_scope())?;
    reuse::judged(&tree, || phase("Local verification", verify_local))?;
    let elapsed = start.elapsed().as_millis();
    if let Some(tree) = &tree
        && clean_tree().as_ref() == Some(tree)
    {
        let common = PathBuf::from(git(&["rev-parse", "--git-common-dir"])?);
        if let Err(error) = record_duration(&common.join("ac-verify"), tree, elapsed) {
            eprintln!("Local verification timing unavailable: {error}");
        }
    }
    record_marker(&tree, slot, elapsed, before, reuse::full_scope())
}

pub fn cases() -> Result {
    assert_eq!(plan_suites(1, None), (false, suites::SHARES));
    assert_eq!(plan_suites(2, Some("8")), (false, 2 * suites::SHARES));
    assert_eq!(plan_suites(4, None), (false, 6));
    assert_eq!(plan_suites(10, Some("1")), (false, 1));
    assert_eq!(plan_suites(10, None), (true, 10 * suites::SHARES));
    platform::cases()?;
    web::cases()?;
    #[cfg(target_os = "linux")]
    lanes::cases()?;
    scope::cases()?;
    reuse::cases()?;
    passed::cases()?;
    formal::cases()?;
    prepare::cases()?;
    overlord::cases()?;
    overlap::cases()?;
    suites::cases()
}
