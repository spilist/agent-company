use std::{path::Path, process::Command};

pub(super) fn configure(server: &mut Command, directory: &Path) {
    if directory.join("terminal-admission-enabled").exists() {
        server.env(
            "AC_TERMINAL_ADMISSION_FIXTURE",
            directory.join("terminal-admission.sock"),
        );
    }
}
