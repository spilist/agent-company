use std::{env, path::Path};

pub type Result<T> = std::result::Result<T, String>;

pub fn target_allowed(os: &str, name: &str) -> bool {
    os != "macos" || name != "codex"
}

pub fn print_for(os: &str, ac: &Path, names: &[String]) -> Result<()> {
    if !matches!(os, "linux" | "macos") {
        return Err(format!("unsupported schedule platform {os}"));
    }
    let program = env::current_exe().map_err(|_| "missing updater".to_string())?;
    let program = program
        .to_str()
        .ok_or_else(|| "invalid executable path".to_string())?;
    let ac = ac.to_str().ok_or_else(|| "invalid ac path".to_string())?;
    let mut settings = Vec::new();
    for key in [
        "PATH",
        "AC_OVERLORD",
        "AC_STORE",
        "AC_WORKER_AGENTS",
        "AC_PERSONAL_PI",
        "AC_PERSONAL_PI_RELEASES",
        "AC_PERSONAL_PI_RELEASE_BYTES",
        "AC_WORKER_UPDATE_STATE",
        "AC_WORKER_UPDATE_INTERVAL_SECS",
        "AC_WORKER_PROFILE_PI",
        "AC_WORKER_PROFILE_CODEX",
        "AC_WORKER_PROFILE_CLAUDE",
        "AC_WORKER_PROFILE_AGY",
        "CODEX_HOME",
        "CLAUDE_CONFIG_DIR",
        "PI_CODING_AGENT_DIR",
        "AC_WORKER_LOADAVG_FILE",
        "LANG",
        "LC_ALL",
        "LC_CTYPE",
    ] {
        if let Ok(value) = env::var(key) {
            settings.push((key, value));
        }
    }
    let home = env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| "missing home directory".to_string())?;
    let home = home
        .to_str()
        .ok_or_else(|| "invalid home directory".to_string())?;
    println!("{}", render(os, program, ac, names, &settings, home)?);
    Ok(())
}

fn render(
    os: &str,
    program: &str,
    ac: &str,
    names: &[String],
    settings: &[(&str, String)],
    home: &str,
) -> Result<String> {
    if let Some(name) = names.iter().find(|name| !target_allowed(os, name)) {
        return Err(format!("{os} schedule must not include {name}"));
    }
    if os != "macos" && !systemd_executable(program) {
        return Err("systemd cannot execute an updater path containing quotes".to_string());
    }
    let mut argv = vec![program, ac];
    argv.extend(names.iter().map(String::as_str));
    for text in argv
        .iter()
        .copied()
        .chain(settings.iter().map(|(_, value)| value.as_str()))
        .chain([home])
    {
        if text.chars().any(char::is_control) {
            return Err("control character in schedule".to_string());
        }
    }
    Ok(if os == "macos" {
        launch_agent(&argv, settings, home)
    } else {
        service(&argv, settings)
    })
}

fn systemd_executable(path: &str) -> bool {
    !path.contains(['\'', '"'])
}

fn service(argv: &[&str], settings: &[(&str, String)]) -> String {
    let escape = |text: &str| {
        text.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('%', "%%")
    };
    let args = argv
        .iter()
        .map(|arg| format!("\"{}\"", escape(arg).replace('$', "$$")))
        .collect::<Vec<_>>()
        .join(" ");
    let vars = settings
        .iter()
        .map(|(key, value)| format!("Environment=\"{key}={}\"\n", escape(value)))
        .collect::<String>();
    format!(
        "[Unit]\nDescription=Update agent CLIs and check worker recognition\n\n[Service]\nType=oneshot\nWorkingDirectory=%h\n{vars}ExecStart={args}\nSuccessExitStatus=75\nNice=12\nUMask=0077\nTimeoutStartSec=10min\nNoNewPrivileges=true"
    )
}

fn launch_agent(argv: &[&str], settings: &[(&str, String)], home: &str) -> String {
    let escape = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let args = argv
        .iter()
        .map(|arg| format!("<string>{}</string>\n", escape(arg)))
        .collect::<String>();
    let vars = settings
        .iter()
        .map(|(key, value)| format!("<key>{key}</key><string>{}</string>\n", escape(value)))
        .collect::<String>();
    let home = escape(home);
    let log = format!("{home}/.local/state/agent-company/worker-update.log");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>org.agent-company.worker-update</string>
<key>ProgramArguments</key><array>{args}</array>
<key>WorkingDirectory</key><string>{home}</string>
<key>EnvironmentVariables</key><dict>{vars}</dict>
<key>StartInterval</key><integer>900</integer>
<key>RunAtLoad</key><true/>
<key>StandardOutPath</key><string>{log}</string>
<key>StandardErrorPath</key><string>{log}</string>
<key>ProcessType</key><string>Background</string>
<key>Umask</key><integer>63</integer>
</dict></plist>"#
    )
}

#[cfg(test)]
mod tests {
    use super::{launch_agent, render, service, systemd_executable, target_allowed};

    #[test]
    fn paths_are_literal_and_only_selected_agents_run() {
        let argv = ["/tools/a & b", "/ac/5%/current", "pi", "agy"];
        let vars = [("PI_CODING_AGENT_DIR", "/d/<worker>".to_owned())];
        let unit = service(&argv, &vars);
        let plist = launch_agent(&argv, &vars, "/fixture");
        assert!(unit.contains("\"/ac/5%%/current\" \"pi\" \"agy\""));
        assert!(plist.contains("/tools/a &amp; b"));
        assert!(plist.contains("/d/&lt;worker&gt;"));
        assert!(!unit.contains("codex") && !plist.contains("codex"));
        assert!(unit.contains("SuccessExitStatus=75\n"));
        assert!(systemd_executable("/tools/a & b%v/worker-update"));
        assert!(!systemd_executable("/tools/a'b/worker-update"));
        assert!(!systemd_executable("/tools/a\"b/worker-update"));
    }

    #[test]
    fn mac_never_schedules_codex() {
        assert!(target_allowed("linux", "codex"));
        assert!(target_allowed("macos", "pi"));
        assert!(target_allowed("macos", "agy"));
        assert!(!target_allowed("macos", "codex"));
    }

    #[test]
    fn platform_entry_rejects_mac_codex_and_regenerates_one_job() {
        let names = ["pi".to_owned(), "agy".to_owned()];
        let vars = [
            ("PI_CODING_AGENT_DIR", "/d/<worker>".to_owned()),
            ("AC_WORKER_PROFILE_CODEX", "profile".to_owned()),
            ("CODEX_HOME", "/d/codex".to_owned()),
            ("AC_WORKER_AGENTS", "/d/agents.json".to_owned()),
            ("AC_STORE", "/d/store".to_owned()),
        ];
        let first = render(
            "macos",
            "/tools/worker-update",
            "/ac",
            &names,
            &vars,
            "/home",
        )
        .unwrap();
        let second = render(
            "macos",
            "/tools/worker-update",
            "/ac",
            &names,
            &vars,
            "/home",
        )
        .unwrap();
        assert_eq!(first, second);
        assert_eq!(first.matches("<key>Label</key>").count(), 1);
        assert_eq!(first.matches("<key>StartInterval</key>").count(), 1);
        assert!(first.contains("<key>AC_WORKER_PROFILE_CODEX</key><string>profile</string>"));
        assert!(first.contains("<key>CODEX_HOME</key><string>/d/codex</string>"));
        assert!(first.contains("<key>AC_WORKER_AGENTS</key><string>/d/agents.json</string>"));
        assert!(first.contains("<key>AC_STORE</key><string>/d/store</string>"));
        assert!(!first.contains("<string>codex</string>"));
        assert!(!first.contains("SuccessExitStatus"));
        let codex = ["pi".to_owned(), "codex".to_owned()];
        let error = render(
            "macos",
            "/tools/worker-update",
            "/ac",
            &codex,
            &vars,
            "/home",
        )
        .unwrap_err();
        assert!(error.contains("macos schedule must not include codex"));
        let linux = render(
            "linux",
            "/tools/worker-update",
            "/ac",
            &names,
            &vars,
            "/home",
        )
        .unwrap();
        assert!(linux.contains("SuccessExitStatus=75\n"));
        assert!(!linux.contains("\"codex\""));
    }
}
