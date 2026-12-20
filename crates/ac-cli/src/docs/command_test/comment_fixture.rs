use std::{fs, path::Path, process::Command};

pub(super) struct Tree<'a>(pub(super) &'a Path);

impl Tree<'_> {
    pub(super) fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub(super) fn git(&self, args: &[&str]) {
        let output = Command::new("git")
            .current_dir(self.0)
            .args(["-c", "user.name=Test", "-c", "user.email=test"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}");
    }

    pub(super) fn run(&self) -> (bool, String) {
        self.run_in("")
    }

    pub(super) fn run_in(&self, folder: &str) -> (bool, String) {
        self.run_options(folder, &[])
    }

    pub(super) fn run_options(&self, folder: &str, options: &[&str]) -> (bool, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .current_dir(self.0.join(folder))
            .env("GITHUB_EVENT_NAME", "")
            .args(["docs", "check", "--profile", "files", "--lengths"])
            .args(options)
            .arg("docs")
            .output()
            .unwrap();
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    }

    pub(super) fn refused(&self, fragment: &str) {
        let (passed, stdout) = self.run();
        assert!(!passed && stdout.contains(fragment), "{fragment}: {stdout}");
    }

    pub(super) fn refused_cases(
        &self,
        directory: &str,
        extension: &str,
        cases: impl IntoIterator<Item = (String, String)>,
    ) {
        let paths: Vec<_> = cases
            .into_iter()
            .enumerate()
            .map(|(index, (source, diagnostic))| {
                let path = format!("{directory}/case-{index}.{extension}");
                self.write(&path, &source);
                (path, diagnostic)
            })
            .collect();
        let (passed, stdout) = self.run();
        assert!(!passed, "{stdout}");
        for (path, diagnostic) in paths {
            let prefix = format!("{path} [comment.new] ");
            assert!(
                stdout.lines().any(|line| line
                    .split_once(&prefix)
                    .is_some_and(|(_, message)| message.contains(&diagnostic))),
                "{path}: {diagnostic}: {stdout}"
            );
            fs::remove_file(self.0.join(path)).unwrap();
        }
    }

    pub(super) fn accepted(&self, case: &str) {
        let (passed, stdout) = self.run();
        assert!(passed, "{case}: {stdout}");
    }
}
