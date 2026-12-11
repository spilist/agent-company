use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

pub(crate) struct Sandbox {
    home: PathBuf,
    overlord: PathBuf,
    slots: PathBuf,
    bin: PathBuf,
}

impl Sandbox {
    pub(crate) fn open(root: &Path) -> Sandbox {
        let home = root.join("home");
        let overlord = root.join("overlord");
        let slots = root.join("slots");
        let bin = root.join("bin");
        for dir in [&home, &overlord, &slots, &bin] {
            fs::create_dir_all(dir).unwrap();
        }
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_ac"), bin.join("ac")).unwrap();
        Sandbox {
            home,
            overlord,
            slots,
            bin,
        }
    }

    pub(crate) fn command(&self) -> Command {
        let path =
            std::env::join_paths([self.bin.as_path(), Path::new("/usr/bin"), Path::new("/bin")])
                .unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
        command
            .env("HOME", &self.home)
            .env("OVERLORD_CONFIG_DIR", &self.overlord)
            .env("AC_SLOTS", &self.slots)
            .env("PATH", &path)
            .env("AC_SYSTEMCTL", "/bin/true");
        command
    }

    pub(crate) fn tailscale(&self, body: &str) {
        fs::write(
            self.bin.join("tailscale"),
            format!("#!/bin/sh\necho '{body}'\n"),
        )
        .unwrap();
        fs::set_permissions(
            self.bin.join("tailscale"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
}

fn git_at(repo: &Path, args: &[&str], ok: bool) {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.success(), ok, "git {args:?}");
}

pub(crate) fn git_repo(root: &Path) -> String {
    let repo = root.join("repo");
    let bin = repo.join("extensions/muse");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("extension.json"), "{\"id\":\"muse\"}").unwrap();
    fs::write(bin.join("observe.py"), "#!/usr/bin/env python3\nnew\n").unwrap();
    fs::set_permissions(
        bin.join("extension.json"),
        fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    fs::set_permissions(bin.join("observe.py"), fs::Permissions::from_mode(0o755)).unwrap();
    git_at(&repo, &["-c", "init.defaultBranch=main", "init"], true);
    git_at(&repo, &["add", "."], true);
    git_at(
        &repo,
        &[
            "-c",
            "user.email=a@x",
            "-c",
            "user.name=a",
            "commit",
            "-m",
            "base",
        ],
        true,
    );
    let output = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .arg("rev-parse")
        .arg("HEAD")
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}
