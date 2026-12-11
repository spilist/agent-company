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
            .env("PATH", &path);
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

    pub(crate) fn bin(&self) -> &Path {
        &self.bin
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

#[test]
fn risky_spawns_are_sandboxed_or_named() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/workspace");
    let mut files = vec![root.join("command_test.rs")];
    for entry in fs::read_dir(root.join("command_test")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
    let marker = "Command::new(env!(\"CARGO_BIN_EXE_ac\"))";
    let mut bad = Vec::new();
    for file in &files {
        if file.ends_with("sandbox.rs") {
            continue;
        }
        let text = fs::read_to_string(file).unwrap();
        let mut rest = text.as_str();
        let mut offset = 0;
        while let Some(at) = rest.find(marker) {
            let start = offset + at;
            let tail = &rest[at..];
            let end = tail[marker.len()..]
                .find("Command::new(")
                .map(|next| marker.len() + next)
                .unwrap_or_else(|| tail.len().min(900));
            let block = &tail[..end];
            let line = text[..start].matches('\n').count() + 1;
            let name = file.file_name().unwrap().to_string_lossy();
            let risky = |needle: &str| {
                block
                    .match_indices("\"workspace\"")
                    .any(|(at, _)| block[at..(at + 48).min(block.len())].contains(needle))
            };
            let needs: &[&str] = if risky("\"upgrade\"") {
                &[
                    ".env(\"HOME\"",
                    ".env(\"OVERLORD_CONFIG_DIR\"",
                    ".env(\"PATH\"",
                    ".env(\"AC_SYSTEMCTL\"",
                ]
            } else if risky("\"init\"") {
                &[
                    ".env(\"HOME\"",
                    ".env(\"OVERLORD_CONFIG_DIR\"",
                    ".env(\"PATH\"",
                ]
            } else if risky("\"look\"") || risky("landing-install-job") {
                &[".env(\"HOME\"", ".env(\"AC_SLOTS\""]
            } else {
                &[]
            };
            if !needs.is_empty() && !needs.iter().all(|env| block.contains(env)) {
                bad.push(format!(
                    "{name}:{line} spawns without {}",
                    needs.join(" and ")
                ));
            }
            offset += at + 1;
            rest = &rest[at + 1..];
        }
    }
    let helper = fs::read_to_string(root.join("command_test/sandbox.rs")).unwrap();
    for env in [
        ".env(\"HOME\"",
        ".env(\"OVERLORD_CONFIG_DIR\"",
        ".env(\"AC_SLOTS\"",
        ".env(\"PATH\"",
    ] {
        assert!(helper.contains(env), "sandbox helper sets {env}");
    }
    assert!(
        bad.is_empty(),
        "risky spawns must be sandboxed: {}",
        bad.join("; ")
    );
}
