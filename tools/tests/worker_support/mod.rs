#![allow(dead_code)]
use std::{
    env, fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
};

pub struct Busy(pub Child);

impl Busy {
    pub fn new(marker: bool) -> Self {
        let mut command = Command::new("/bin/sleep");
        command.arg("60").stdin(Stdio::null());
        if marker {
            command.env("AC_WORKER_PI", "1");
        } else {
            command.env_remove("AC_WORKER_PI");
        }
        Busy(command.spawn().unwrap())
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub struct Fixture {
    pub temp: tempfile::TempDir,
    pub home: PathBuf,
    pub path_dir: PathBuf,
    pub worker_bin: PathBuf,
    pub personal_path: PathBuf,
    pub personal_prefix: PathBuf,
    pub worker_config: PathBuf,
    pub worker_asset: PathBuf,
    pub releases: PathBuf,
    pub state: PathBuf,
    pub update_log: PathBuf,
    pub ac: PathBuf,
    pub pgrep: PathBuf,
    pub real_path: String,
}

pub fn fake(path: &Path) {
    fs::copy(env!("CARGO_BIN_EXE_worker-update-fixture"), path).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

impl Fixture {
    pub fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        let path_dir = temp.path().join("path");
        let worker_bin = temp.path().join("worker-tools/pi-1.10.0/bin");
        let personal_prefix = temp.path().join("personal-prefix");
        let personal_path = temp.path().join("personal-bin/pi");
        let releases = temp.path().join("pi-releases");
        let state = temp.path().join("state/worker-update.json");
        let update_log = temp.path().join("update-env.log");
        let pgrep = temp.path().join("pgrep.txt");
        let worker_config = temp.path().join("worker-config");
        let worker_asset = temp.path().join("worker-tools/pi-1.10.0/asset.txt");
        for dir in [
            home.as_path(),
            path_dir.as_path(),
            worker_bin.as_path(),
            personal_path.parent().unwrap(),
            worker_config.as_path(),
        ] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(
            worker_config.join("settings.json"),
            "worker-config-sentinel",
        )
        .unwrap();
        fs::write(&worker_asset, "worker-asset-sentinel").unwrap();
        let ac = temp.path().join("ac");
        fake(&ac);
        let pgrep_script = path_dir.join("pgrep");
        fake(&pgrep_script);
        let worker_pi = worker_bin.join("pi");
        fake(&worker_pi);
        let package = personal_prefix.join("lib/node_modules/@earendil-works/pi-coding-agent");
        fs::create_dir_all(package.join("dist/bundle")).unwrap();
        fs::write(
            package.join("package.json"),
            r#"{"name":"@earendil-works/pi-coding-agent","bin":{"pi":"dist/bundle/cli.js"}}"#,
        )
        .unwrap();
        fs::write(package.join("VERSION"), "1.0.0\n").unwrap();
        fake(&package.join("dist/bundle/cli.js"));
        fs::create_dir_all(personal_prefix.join("bin")).unwrap();
        symlink(
            "../lib/node_modules/@earendil-works/pi-coding-agent/dist/bundle/cli.js",
            personal_prefix.join("bin/pi"),
        )
        .unwrap();
        symlink(personal_prefix.join("bin/pi"), &personal_path).unwrap();
        for name in ["agy", "codex"] {
            let file = path_dir.join(format!(".{name}.version"));
            fs::write(&file, "1.0.0\n").unwrap();
            fake(&path_dir.join(name));
        }
        let real_path = env::var("PATH").unwrap_or_default();
        Fixture {
            temp,
            home,
            path_dir,
            worker_bin,
            personal_path,
            personal_prefix,
            worker_config,
            worker_asset,
            releases,
            state,
            update_log,
            ac,
            pgrep,
            real_path,
        }
    }

    pub fn path(&self) -> String {
        format!(
            "{}:{}:{}",
            self.path_dir.display(),
            self.worker_bin.display(),
            self.real_path
        )
    }

    pub fn run(&self, args: &[&str], extra: &[(&str, &str)]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_worker-update"));
        command
            .args(args)
            .env_clear()
            .env("PATH", self.path())
            .env("HOME", &self.home)
            .env("AC_PERSONAL_PI", &self.personal_path)
            .env("AC_PERSONAL_PI_RELEASES", &self.releases)
            .env("PI_CODING_AGENT_DIR", &self.worker_config)
            .env("AC_WORKER_UPDATE_STATE", &self.state)
            .env("AC_PERSONAL_PI_RELEASE_BYTES", "10000000")
            .env("FAKE_PGREP_FILE", &self.pgrep)
            .env("FAKE_UNRECOGNIZED", "")
            .env("FAKE_FAIL_PI", "")
            .env("FAKE_FAIL_AGY", "")
            .env("FAKE_FAIL_CODEX", "")
            .env("FAKE_BAD_CREDIT", "")
            .env("FAKE_UPDATE_LOG", &self.update_log);
        for (key, value) in extra {
            command.env(key, value);
        }
        command.output().unwrap()
    }

    pub fn mark(&self, name: &str, pid: u32) {
        fs::write(&self.pgrep, format!("{name} {pid}\n")).unwrap();
    }

    pub fn clear(&self) {
        let _ = fs::remove_file(&self.pgrep);
    }

    pub fn release_dirs(&self) -> usize {
        fs::read_dir(&self.releases)
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok())
                    .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
                    .count()
            })
            .unwrap_or(0)
    }
}

pub fn text(output: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}
