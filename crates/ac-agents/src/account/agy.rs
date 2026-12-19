//! Bind the Antigravity CLI 1.6.0 login without opening its token storage.
use super::{Identity, Result, identity as account_identity, shell};
use sha2::{Digest, Sha256};
use std::{
    fmt,
    io::Read,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub(super) const FORCE_FILE: &str = "AGY_CLI_FORCE_FILE_TOKEN_STORAGE";
const LIMIT: Duration = Duration::from_secs(5);
const OUTPUT_LIMIT: usize = 64 * 1024;

/// The CLI is installed but its account is missing or expired.
#[derive(Debug)]
pub struct LoginRequired;

impl fmt::Display for LoginRequired {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("The CLI login is missing or expired")
    }
}

impl std::error::Error for LoginRequired {}

enum Status {
    SignedIn(String),
    NotSignedIn,
    Unreadable,
}

pub(super) fn identity(
    home: &Path,
    executable: Option<&Path>,
    path: Option<&str>,
) -> Result<Identity> {
    let env_path = path
        .map(str::to_owned)
        .unwrap_or_else(|| std::env::var("PATH").unwrap_or_default());
    let executable = match executable {
        Some(executable) => executable.to_path_buf(),
        None => shell::executable(&env_path, "agy").ok_or("Worker CLI is not installed")?,
    };
    let email = match status(&executable, home, &env_path)? {
        Status::SignedIn(email) => email,
        Status::NotSignedIn => return Err(Box::new(LoginRequired)),
        Status::Unreadable => return Err("Cannot read the CLI account configuration".into()),
    };
    let digest = Sha256::digest(email.as_bytes());
    Ok(Identity::plain(account_identity("google", &digest)?, false))
}

fn status(executable: &Path, home: &Path, env_path: &str) -> Result<Status> {
    let path = if env_path.is_empty() {
        "/usr/bin:/bin".to_owned()
    } else {
        env_path.to_owned()
    };
    let mut command = Command::new(executable);
    command
        .args(["login", "--status"])
        .env_clear()
        .env("HOME", home)
        .env("PATH", path)
        .env(FORCE_FILE, "1")
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(_) => return Ok(Status::Unreadable),
    };
    let Some(mut output) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Ok(Status::Unreadable);
    };
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 4096];
        while bytes.len() < OUTPUT_LIMIT {
            match output.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let keep = n.min(OUTPUT_LIMIT - bytes.len());
                    bytes.extend_from_slice(&chunk[..keep]);
                }
            }
        }
        let _ = send.send(bytes);
    });
    let deadline = Instant::now() + LIMIT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(25)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let bytes = receive
        .recv_timeout(Duration::from_millis(500))
        .unwrap_or_default();
    let Some(status) = status else {
        return Ok(Status::Unreadable);
    };
    if !status.success() {
        return Ok(if status.code() == Some(1) {
            Status::NotSignedIn
        } else {
            Status::Unreadable
        });
    }
    let stdout = String::from_utf8_lossy(&bytes);
    Ok(signed_in(&stdout).map_or(Status::Unreadable, Status::SignedIn))
}

pub(super) fn signed_in(stdout: &str) -> Option<String> {
    for line in stdout.lines() {
        let line = line.trim_start();
        let Some(rest) = line.strip_prefix("Signed in as ") else {
            continue;
        };
        let Some((email, _)) = rest.split_once(" (Google OAuth)") else {
            continue;
        };
        let email = email.trim();
        if !email.is_empty()
            && email.len() <= 320
            && email.chars().all(|c| !c.is_whitespace() && !c.is_control())
        {
            return Some(email.to_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::Binding;
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    const SECRET: &str = "TOKEN_SECRET_DO_NOT_LEAK";

    fn script(body: &str) -> String {
        format!("{}{}\n{}", "#!", "/bin/sh", body)
    }

    fn fake(dir: &Path) -> PathBuf {
        let path = dir.join("agy");
        let body = r#"
if [ "$1 $2" = "login --status" ]; then
  echo "$HOME" > "$HOME/seen-home"
  echo "${AGY_CLI_FORCE_FILE_TOKEN_STORAGE:-}" > "$HOME/seen-force"
  if [ -f "$HOME/email" ]; then
    printf 'Signed in as %s (Google OAuth).\n' "$(cat "$HOME/email")"
    exit 0
  fi
  echo TOKEN_SECRET_DO_NOT_LEAK >&2
  exit 1
fi
exit 2
"#;
        fs::write(&path, script(body)).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn status_identity_hashes_the_email_binds_the_login_and_never_exposes_the_token() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let token = home.join(".gemini/antigravity-cli/antigravity-oauth-token-unified");
        fs::create_dir_all(token.parent().unwrap()).unwrap();
        fs::write(&token, SECRET).unwrap();
        fs::write(home.join("email"), "account-private").unwrap();
        let exe = fake(home);
        let id = identity(home, Some(&exe), None).unwrap();
        assert_eq!(id.account, "google:1a40d318853e04e906f7");
        assert_eq!(
            fs::read_to_string(home.join("seen-home")).unwrap().trim(),
            home.display().to_string()
        );
        assert_eq!(
            fs::read_to_string(home.join("seen-force")).unwrap().trim(),
            "1"
        );
        let binding = Binding {
            agent: "agy".into(),
            account: id.account,
            home: home.into(),
            config: None,
            executable: Some(exe),
            path: Some("/bin".into()),
            opencode_db: false,
            route: None,
            own_sign_in_chosen: false,
        };
        binding.verify(&|_, _, _| None).unwrap();
        let encoded = String::from_utf8(serde_json::to_vec(&binding).unwrap()).unwrap();
        assert!(!encoded.contains(SECRET));
        assert!(!encoded.contains("account-private"));
        let mut command = Command::new("agy");
        binding.apply(&mut command);
        assert!(command.get_envs().any(|(key, value)| {
            key == std::ffi::OsStr::new(FORCE_FILE) && value == Some(std::ffi::OsStr::new("1"))
        }));
        fs::write(home.join("email"), "other-account").unwrap();
        let error = binding.verify(&|_, _, _| None).unwrap_err().to_string();
        assert!(error.contains("does not match") && !error.contains("other-account"));
        assert!(!error.contains(SECRET));
    }

    #[test]
    fn agy_takes_no_profile_setting() {
        let dir = tempfile::tempdir().unwrap();
        let exe = fake(dir.path());
        let error = match super::super::read_identity_at(
            "agy",
            dir.path(),
            None,
            Some("unexpected"),
            &|_, _, _| None,
            Some(&exe),
            None,
        ) {
            Err(error) => error,
            Ok(_) => panic!("profile should be refused"),
        };
        assert!(error.to_string().contains("takes no profile"));
    }

    #[test]
    fn missing_or_expired_login_is_required_while_unreadable_output_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let exe = fake(home);
        let error = match identity(home, Some(&exe), None) {
            Err(error) => error,
            Ok(_) => panic!("login should fail"),
        };
        assert!(error.downcast_ref::<LoginRequired>().is_some());
        assert!(!error.to_string().contains(SECRET));
        fs::write(
            &exe,
            script("if [ \"$1 $2\" = \"login --status\" ]; then echo garbage; exit 0; fi\nexit 2"),
        )
        .unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        let error = match identity(home, Some(&exe), None) {
            Err(error) => error,
            Ok(_) => panic!("login should fail"),
        };
        assert!(error.downcast_ref::<LoginRequired>().is_none());
        assert!(
            error
                .to_string()
                .contains("Cannot read the CLI account configuration")
        );
        fs::write(
            &exe,
            script("if [ \"$1 $2\" = \"login --status\" ]; then exit 2; fi\nexit 2"),
        )
        .unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        let error = match identity(home, Some(&exe), None) {
            Err(error) => error,
            Ok(_) => panic!("login should fail"),
        };
        assert!(error.downcast_ref::<LoginRequired>().is_none());
        assert_eq!(
            signed_in("Signed in as account-private (Google OAuth).\n").as_deref(),
            Some("account-private")
        );
        assert_eq!(signed_in("Error: not signed in\n"), None);
    }
}
