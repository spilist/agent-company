use super::{Result, command, env, run};
use std::path::Path;

pub fn prepare() -> Result {
    if env::var("GITHUB_ACTIONS").as_deref() != Ok("true") {
        return Err("ci-isolation only runs in GitHub Actions".into());
    }
    if !Path::new("/usr/bin/bwrap").is_file() || !Path::new("/usr/bin/strace").is_file() {
        run(command("sudo").args(["apt-get", "update"]))?;
        run(command("sudo").args(["apt-get", "install", "-y", "bubblewrap", "strace"]))?;
    }
    let _ = run(command("sudo").args([
        "sysctl",
        "-w",
        "kernel.apparmor_restrict_unprivileged_userns=0",
    ]));
    Ok(())
}
