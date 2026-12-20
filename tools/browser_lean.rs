use super::*;

pub(super) fn browser_lean(cmd: &mut Command, targets: &Targets) -> io::Result<()> {
    let elan = env::var_os("ELAN_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| targets.home.join(".elan"));
    targets.check_mount(&elan)?;
    cmd.arg("--ro-bind")
        .arg(&elan)
        .arg("/guard/elan")
        .env("ELAN_HOME", "/guard/elan")
        .env("PATH", "/guard/elan/bin:/guard:/usr/bin:/bin");
    Ok(())
}
