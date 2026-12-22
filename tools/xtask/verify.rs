//! Admission and timing for full local verification.
#[cfg(target_os = "linux")]
mod cancel;
use super::{Result, clean_tree, git, phase, verify_run::verify_local};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

#[cfg(target_os = "linux")]
use std::process::{Command, Stdio};

#[cfg(target_os = "linux")]
mod lanes {
    use super::*;
    use rustix::thread::{CpuSet, sched_getaffinity, sched_setaffinity};

    #[derive(Debug, PartialEq, Eq)]
    struct Plan {
        reserve: usize,
        reserved: Vec<usize>,
        lanes: Vec<Vec<usize>>,
    }

    fn partition(cpus: Vec<usize>, reserve: usize, lane_width: usize) -> Plan {
        let reserve = if cpus.len() <= 1 {
            0
        } else {
            reserve.min(cpus.len() - 1)
        };
        let usable = &cpus[..cpus.len() - reserve];
        let reserved = cpus[usable.len()..].to_vec();
        let count = (usable.len() / lane_width).max(1);
        let width = usable.len() / count;
        let extra = usable.len() % count;
        let mut lanes = Vec::with_capacity(count);
        let mut at = 0;
        for lane in 0..count {
            let size = width + usize::from(lane < extra);
            lanes.push(usable[at..at + size].to_vec());
            at += size;
        }
        Plan {
            reserve,
            reserved,
            lanes,
        }
    }

    fn standard(cpus: Vec<usize>) -> Plan {
        let full_lanes = cpus.len() / 10;
        let wanted = if cpus.len() <= 1 {
            0
        } else {
            (cpus.len() / 4).clamp(1, 4).min(cpus.len() - 1)
        };
        let reserve = if full_lanes == 0 {
            wanted
        } else {
            wanted.min(cpus.len() - full_lanes * 10)
        };
        partition(cpus, reserve, 10)
    }

    fn parse_cpu_list(text: &str) -> Result<Vec<usize>> {
        let mut cpus = Vec::new();
        for part in text.trim().split(',').filter(|part| !part.is_empty()) {
            let (first, last) = match part.split_once('-') {
                Some((first, last)) => (first, last),
                None => (part, part),
            };
            let first: usize = first.parse()?;
            let last: usize = last.parse()?;
            if last < first {
                return Err(format!("CPU range ends before it starts: {part}").into());
            }
            cpus.extend(first..=last);
        }
        cpus.sort_unstable();
        cpus.dedup();
        Ok(cpus)
    }

    fn cpus(set: &CpuSet) -> Vec<usize> {
        (0..CpuSet::MAX_CPU)
            .filter(|cpu| set.is_set(*cpu))
            .collect()
    }

    fn machine() -> Result<Vec<usize>> {
        if let Ok(text) = fs::read_to_string("/sys/devices/system/cpu/online") {
            let cpus = parse_cpu_list(&text)?;
            if !cpus.is_empty() {
                return Ok(cpus);
            }
        }
        Ok(cpus(&sched_getaffinity(None)?))
    }

    pub(super) fn state_dir() -> PathBuf {
        let runtime = PathBuf::from(format!("/run/user/{}", rustix::process::getuid().as_raw()));
        let root = if runtime.is_dir() {
            runtime
        } else if let Some(home) = std::env::var_os("HOME").filter(|home| !home.is_empty()) {
            PathBuf::from(home).join(".cache")
        } else {
            std::env::temp_dir().join(format!("ac-verify-{}", rustix::process::getuid().as_raw()))
        };
        root.join("agent-company/verify-lanes")
    }

    fn mask(cpus: &[usize]) -> Result<CpuSet> {
        let mut set = CpuSet::new();
        for cpu in cpus {
            if *cpu >= CpuSet::MAX_CPU {
                return Err(format!("CPU {cpu} exceeds the affinity set").into());
            }
            set.set(*cpu);
        }
        Ok(set)
    }

    fn show(cpus: &[usize]) -> String {
        cpus.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",")
    }

    pub(super) struct Lease {
        _files: Vec<fs::File>,
        lane: Option<usize>,
        cpus: Vec<usize>,
        waited: f64,
    }

    impl Lease {
        pub(super) fn lock_name(&self) -> String {
            match self.lane {
                Some(index) => format!("lane-{index}.lock"),
                None => "reserve.lock".into(),
            }
        }

        pub(super) fn lock_fd(&self) -> Result<i32> {
            use std::os::fd::AsRawFd;
            self._files
                .first()
                .map(|file| file.as_raw_fd())
                .ok_or_else(|| "Lease has no descriptor".into())
        }
    }

    fn open_lock(dir: &Path, name: &str) -> Result<fs::File> {
        Ok(fs::File::options()
            .create(true)
            .append(true)
            .open(dir.join(name))?)
    }

    fn try_file(file: &fs::File) -> Result<bool> {
        match file.try_lock() {
            Ok(()) => Ok(true),
            Err(fs::TryLockError::WouldBlock) => Ok(false),
            Err(fs::TryLockError::Error(error)) => Err(error.into()),
        }
    }

    pub(super) fn acquire_file(dir: &Path, name: &str) -> Result<Option<fs::File>> {
        let file = open_lock(dir, name)?;
        if !try_file(&file)? {
            return Ok(None);
        }
        rustix::io::fcntl_setfd(&file, rustix::io::FdFlags::empty())?;
        Ok(Some(file))
    }

    fn candidates(plan: &Plan, allowed: &[usize]) -> Vec<(usize, Vec<usize>)> {
        let mut choices = plan
            .lanes
            .iter()
            .enumerate()
            .map(|(index, lane)| {
                let overlap = lane
                    .iter()
                    .copied()
                    .filter(|cpu| allowed.contains(cpu))
                    .collect();
                (index, overlap)
            })
            .filter(|(_, overlap): &(usize, Vec<usize>)| !overlap.is_empty())
            .collect::<Vec<_>>();
        choices.sort_by_key(|(index, overlap)| (std::cmp::Reverse(overlap.len()), *index));
        choices
    }

    fn reserved_overlap(plan: &Plan, allowed: &[usize]) -> Vec<usize> {
        plan.reserved
            .iter()
            .copied()
            .filter(|cpu| allowed.contains(cpu))
            .collect()
    }

    pub(super) fn acquire_in(dir: &Path) -> Result<Lease> {
        let allowed = cpus(&sched_getaffinity(None)?);
        let plan = standard(machine()?);
        fs::create_dir_all(dir)?;
        let choices = candidates(&plan, &allowed);
        let started = Instant::now();
        loop {
            for (index, chosen) in &choices {
                if let Some(file) = acquire_file(dir, &format!("lane-{index}.lock"))? {
                    let file = vec![file];
                    sched_setaffinity(None, &mask(chosen)?)?;
                    return Ok(Lease {
                        _files: file,
                        lane: Some(*index),
                        cpus: chosen.clone(),
                        waited: started.elapsed().as_secs_f64(),
                    });
                }
            }
            if choices.is_empty() {
                let overlap = reserved_overlap(&plan, &allowed);
                if !overlap.is_empty()
                    && let Some(file) = acquire_file(dir, "reserve.lock")?
                {
                    sched_setaffinity(None, &mask(&overlap)?)?;
                    return Ok(Lease {
                        _files: vec![file],
                        lane: None,
                        cpus: overlap,
                        waited: started.elapsed().as_secs_f64(),
                    });
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }

    fn acquire() -> Result<Lease> {
        acquire_in(&state_dir())
    }

    pub fn run() -> Result<Lease> {
        let lease = acquire()?;
        match lease.lane {
            Some(index) => eprintln!(
                "Local verification reservation: lane {} [{}]; waited {:.2}s",
                index + 1,
                show(&lease.cpus),
                lease.waited
            ),
            None => eprintln!(
                "Local verification reservation: reserved CPU set [{}]; waited {:.2}s",
                show(&lease.cpus),
                lease.waited
            ),
        }
        Ok(lease)
    }

    pub fn reservation_probe(millis: u64) -> Result {
        let lease = run()?;
        let inherited = Command::new(std::env::current_exe()?)
            .arg("verify-affinity-mask")
            .output()?;
        if !inherited.status.success() {
            return Err("Reservation probe child failed".into());
        }
        let parallelism = std::thread::available_parallelism()?.get();
        if parallelism > lease.cpus.len() {
            return Err(format!(
                "Effective CPU count {parallelism} exceeds reservation {}",
                lease.cpus.len()
            )
            .into());
        }
        print!("{}", String::from_utf8(inherited.stdout)?);
        std::thread::sleep(std::time::Duration::from_millis(millis));
        drop(lease);
        Ok(())
    }

    pub fn cases() -> Result {
        assert_eq!(
            standard((0..36).collect()),
            Plan {
                reserve: 4,
                reserved: (32..36).collect(),
                lanes: vec![(0..11).collect(), (11..22).collect(), (22..32).collect()]
            }
        );
        assert_eq!(
            standard((0..16).collect()).lanes,
            vec![(0..12).collect::<Vec<_>>()]
        );
        assert_eq!(
            standard((0..10).collect()).lanes,
            vec![(0..10).collect::<Vec<_>>()]
        );
        assert_eq!(
            standard((0..20).collect()).lanes,
            vec![(0..10).collect::<Vec<_>>(), (10..20).collect::<Vec<_>>()]
        );
        assert_eq!(standard(vec![0, 1]).lanes, vec![vec![0]]);
        assert_eq!(
            parse_cpu_list("12-17,30-35")?,
            (12..=17).chain(30..=35).collect::<Vec<_>>()
        );
        let example = standard((0..36).collect());
        assert_eq!(candidates(&example, &(0..36).collect::<Vec<_>>()).len(), 3);
        assert_eq!(
            candidates(&example, &(12..=17).collect::<Vec<_>>()),
            vec![(1, (12..=17).collect())]
        );
        assert!(candidates(&example, &(32..36).collect::<Vec<_>>()).is_empty());
        assert_eq!(
            reserved_overlap(&example, &(32..36).collect::<Vec<_>>()),
            (32..36).collect::<Vec<_>>()
        );
        for count in 1..=128 {
            let plan = standard((0..count).collect());
            let mut assigned = plan.reserved.clone();
            assigned.extend(plan.lanes.iter().flatten().copied());
            assigned.sort_unstable();
            assert_eq!(assigned, (0..count).collect::<Vec<_>>());
            if count >= 10 {
                assert!(plan.lanes.iter().all(|lane| lane.len() >= 10));
            }
        }

        let dir = tempfile::tempdir()?;
        let held = open_lock(dir.path(), "probe.lock")?;
        assert!(try_file(&held)?);
        for (name, expected) in [("probe.lock", "busy"), ("other.lock", "acquired")] {
            let output = Command::new(std::env::current_exe()?)
                .args([
                    "verify-lock-probe",
                    dir.path().to_str().ok_or("Non-UTF-8 path")?,
                    name,
                ])
                .output()?;
            assert!(output.status.success(), "{output:?}");
            assert_eq!(String::from_utf8(output.stdout)?.trim(), expected);
        }
        drop(held);
        let output = Command::new(std::env::current_exe()?)
            .args([
                "verify-lock-probe",
                dir.path().to_str().ok_or("Non-UTF-8 path")?,
                "probe.lock",
            ])
            .output()?;
        assert!(output.status.success(), "{output:?}");
        assert_eq!(String::from_utf8(output.stdout)?.trim(), "acquired");

        let allowed = cpus(&sched_getaffinity(None)?);
        let chosen = allowed.first().copied().ok_or("No allowed CPU")?;
        let output = Command::new(std::env::current_exe()?)
            .args(["verify-affinity-probe", &chosen.to_string()])
            .stdin(Stdio::null())
            .output()?;
        assert!(output.status.success(), "{output:?}");
        assert_eq!(String::from_utf8(output.stdout)?.trim(), chosen.to_string());
        super::cancel::cases()?;
        Ok(())
    }

    pub fn lock_probe(dir: &str, name: &str) -> Result {
        let file = open_lock(Path::new(dir), name)?;
        println!("{}", if try_file(&file)? { "acquired" } else { "busy" });
        Ok(())
    }

    pub fn affinity_probe(cpu: &str) -> Result {
        let cpu: usize = cpu.parse()?;
        sched_setaffinity(None, &mask(&[cpu])?)?;
        let child = Command::new(std::env::current_exe()?)
            .arg("verify-affinity-mask")
            .output()?;
        if !child.status.success() {
            return Err("Affinity probe child failed".into());
        }
        print!("{}", String::from_utf8(child.stdout)?);
        Ok(())
    }

    pub fn affinity_mask() -> Result {
        println!("{}", show(&cpus(&sched_getaffinity(None)?)));
        Ok(())
    }
}

pub(super) fn machine_dir() -> PathBuf {
    #[cfg(target_os = "linux")]
    return lanes::state_dir();
    #[cfg(not(target_os = "linux"))]
    PathBuf::from("target")
}

pub fn reserved(work: impl FnOnce() -> Result) -> Result {
    #[cfg(target_os = "linux")]
    let lease = phase("Verification CPU reservation", lanes::run)?;
    #[cfg(target_os = "linux")]
    super::verify_run::set_lease_fd(lease.lock_fd()?);
    work()
}

pub fn run() -> Result {
    let tree = clean_tree();
    let slot = super::slot()?;
    let documents = super::docscope::local(Path::new("."), tree.is_some())?;
    let scope = if documents.is_some() {
        super::docscope::DOCS_SCOPE
    } else {
        super::reuse::full_scope()
    };
    if super::reuse::skip_if_reused(&tree, slot, scope)? {
        return Ok(());
    }
    if let Some(docs) = documents {
        return super::verify_run::documents_pass(&tree, slot, &docs.files);
    }
    #[cfg(target_os = "linux")]
    let lease = phase("Verification CPU reservation", lanes::run)?;
    #[cfg(target_os = "linux")]
    super::verify_run::set_lease_fd(lease.lock_fd()?);
    #[cfg(not(target_os = "linux"))]
    let (_lease, waited) = phase(
        "Verification machine reservation",
        super::verify_run::Single::acquire,
    )?;
    #[cfg(not(target_os = "linux"))]
    eprintln!("Local verification reservation: machine lock; waited {waited:.2}s");

    if tree.is_some() && tree != clean_tree() {
        return Err("Working tree changed while waiting for verification".into());
    }
    if super::reuse::skip_if_reused(&tree, slot, super::reuse::full_scope())? {
        return Ok(());
    }
    let start = Instant::now();
    let before = tree
        .as_ref()
        .and_then(|_| super::reuse::fingerprint_for(slot, super::reuse::full_scope()));
    phase("Local verification", verify_local)?;
    let elapsed = start.elapsed().as_millis();
    if let Some(tree) = &tree
        && clean_tree().as_ref() == Some(tree)
    {
        let common = PathBuf::from(git(&["rev-parse", "--git-common-dir"])?);
        if let Err(error) =
            super::verify_run::record_duration(&common.join("ac-verify"), tree, elapsed)
        {
            eprintln!("Local verification timing unavailable: {error}");
        }
    }
    super::verify_run::record_marker(&tree, slot, elapsed, before, super::reuse::full_scope())?;
    Ok(())
}

pub fn cases() -> Result {
    super::platform::cases()?;
    super::web::cases()?;
    #[cfg(target_os = "linux")]
    lanes::cases()?;
    super::docscope::cases()?;
    super::reuse::cases()?;
    super::suites::cases()?;
    Ok(())
}

pub fn reservation_probe(millis: &str) -> Result {
    #[cfg(target_os = "linux")]
    lanes::reservation_probe(millis.parse()?)?;
    #[cfg(not(target_os = "linux"))]
    let _ = millis;
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn fixture(args: &[&str]) -> Result {
    match args {
        ["lock", dir, name] => lanes::lock_probe(dir, name),
        ["lock", dir, _name, "cancel", mode] => cancel::cancel_probe(dir, mode),
        ["lock", _dir, _name, "hold"] => cancel::hold_probe(),
        ["lock", dir, _name, "link"] => cancel::link_probe(dir),
        ["affinity", cpu] => lanes::affinity_probe(cpu),
        ["mask"] => lanes::affinity_mask(),
        _ => Err("Unknown verification lane fixture".into()),
    }
}

#[cfg(not(target_os = "linux"))]
pub fn fixture(_args: &[&str]) -> Result {
    Err("Verification lane probes require Linux".into())
}
