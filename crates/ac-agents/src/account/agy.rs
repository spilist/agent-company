use super::{Identity, Result, identity as account_identity, shell};
use sha2::{Digest, Sha256};
use std::{fmt, path::Path};

#[path = "../../../../vendor/overlord/src/quota_collect/agy_status.rs"]
mod agy_status;
pub(super) use agy_status::FORCE_FILE;
use agy_status::Status;

#[derive(Debug)]
pub struct LoginRequired;

impl fmt::Display for LoginRequired {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("The CLI login is missing or expired")
    }
}

impl std::error::Error for LoginRequired {}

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
    let email = match agy_status::read(&executable, home, &env_path) {
        Status::SignedIn(email) => email,
        Status::NotSignedIn => return Err(Box::new(LoginRequired)),
        Status::Unreadable => return Err("Cannot read the CLI account configuration".into()),
    };
    let digest = Sha256::digest(email.as_bytes());
    Ok(Identity::plain(account_identity("google", &digest)?, false))
}

#[cfg(test)]
mod tests {
    use super::super::Binding;
    use super::*;
    use agy_status::{OUTPUT_LIMIT, signed_in};
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;

    const SECRET: &str = "TOKEN_SECRET_DO_NOT_LEAK";

    fn fake(dir: &Path) -> PathBuf {
        let body = r#"
if [ "$#" = 1 ] && [ "$1" = "--status" ]; then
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
        fs::write(dir.join("login"), body).unwrap();
        PathBuf::from("/bin/sh")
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
        fs::write(home.join("login"), "echo garbage").unwrap();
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
        fs::write(home.join("login"), "exit 2").unwrap();
        let error = match identity(home, Some(&exe), None) {
            Err(error) => error,
            Ok(_) => panic!("login should fail"),
        };
        assert!(error.downcast_ref::<LoginRequired>().is_none());
        assert_eq!(
            signed_in("Signed in as account-private (Google OAuth).\n", "").as_deref(),
            Some("account-private")
        );
        assert_eq!(signed_in("Error: not signed in\n", ""), None);
    }

    #[test]
    fn conflicting_or_incomplete_status_is_unverified_until_the_next_good_reading() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let exe = fake(home);
        fs::write(home.join("login"), "cat out; cat err >&2; exit $(cat code)").unwrap();
        let a = "Signed in as account-alpha (Google OAuth).";
        let b = "Signed in as account-beta (Google OAuth).";
        let failed = "Error: not signed in";
        let check = |out: &str, err: &str, code: &str| {
            fs::write(home.join("out"), out).unwrap();
            fs::write(home.join("err"), err).unwrap();
            fs::write(home.join("code"), code).unwrap();
            agy_status::read(&exe, home, "/usr/bin:/bin")
        };
        for (out, err, code) in [
            (format!("{a}\n{b}"), "", "0"),
            (format!("{b}\n{a}"), "", "0"),
            (format!("{failed}\n{a}"), "", "0"),
            (format!("{a}\nSigned in as account-beta (Google"), "", "0"),
            (format!("{a}\n{}", "x".repeat(OUTPUT_LIMIT)), "", "0"),
            (a.to_string(), failed, "0"),
            (a.to_string(), "", "1"),
        ] {
            assert!(matches!(check(&out, err, code), Status::Unreadable));
        }
        fs::write(home.join("login"), "cat out; sleep 2 & exit 0").unwrap();
        assert!(matches!(check(a, "", "0"), Status::Unreadable));
        fs::write(home.join("login"), "cat out").unwrap();
        assert!(matches!(check(a, "", "0"), Status::SignedIn(id) if id == "account-alpha"));
    }
}
