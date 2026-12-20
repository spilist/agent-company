use super::*;
use std::process::Command;

fn bash(command: &str) -> Value {
    json!({"tool_name":"Bash","tool_input":{"command":command}})
}

fn installed_shells_sh_bash_and_zsh_if_present() -> Vec<std::path::PathBuf> {
    let find = |name: &str| {
        ["/bin", "/usr/bin"]
            .iter()
            .map(|dir| Path::new(dir).join(name))
            .find(|path| path.exists())
    };
    let mut found = vec![find("sh").unwrap(), find("bash").unwrap()];
    found.extend(find("zsh"));
    found
}

fn argv_of_each_ac_run(
    shell: &Path,
    command: &str,
    bin: &Path,
) -> std::result::Result<Vec<Vec<String>>, String> {
    let log = tempfile::NamedTempFile::new().unwrap();
    let flags: &[&str] = if shell.ends_with("zsh") {
        &["-f", "-c"]
    } else {
        &["-c"]
    };
    let output = Command::new(shell)
        .args(flags)
        .arg(command)
        .env_clear()
        .env("PATH", bin)
        .env("AC_LOG", log.path())
        .output()
        .unwrap();
    if !output.status.success() || !output.stdout.is_empty() || !output.stderr.is_empty() {
        return Err(format!("{output:?}"));
    }
    let recorded = fs::read(log.path()).unwrap();
    let text = String::from_utf8(recorded).map_err(|e| e.to_string())?;
    let mut fields = text.split_terminator('\0');
    let mut calls = Vec::new();
    while let Some(count) = fields.next() {
        let count: usize = count.parse().map_err(|_| format!("bad count {count:?}"))?;
        calls.push(fields.by_ref().take(count).map(str::to_owned).collect());
    }
    Ok(calls)
}

fn argc_then_nul_terminated_argv_recorder() -> tempfile::TempDir {
    let bin = tempfile::tempdir().unwrap();
    let ac = bin.path().join("ac");
    let shebang_built_like_other_admitted_fakes = concat!(
        "#!",
        "/bin/sh\nprintf '%s\\0' \"$#\" \"$@\" >>\"$AC_LOG\"\n"
    );
    fs::write(&ac, shebang_built_like_other_admitted_fakes).unwrap();
    let mut permissions = fs::metadata(&ac).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
    fs::set_permissions(&ac, permissions).unwrap();
    bin
}

fn single_quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

fn double_quoted(text: &str) -> String {
    let mut quoted = String::from('"');
    for c in text.chars() {
        if matches!(c, '$' | '`' | '"' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted + "\""
}

const BODIES: [&str; 9] = [
    "탭\t구분\r\n다음 줄 (CRLF)",
    "control \u{1} and \u{7f} stay",
    "확인했습니다; 다시 봤다 (두 번).",
    "첫 줄\n둘째 줄 (괄호); 끝",
    "it's $HOME and `id` and $(id)",
    "say \"quoted\" & | > < \\ done",
    "",
    "#not a comment ~ * ? [x] {a,b} !!",
    "trailing backslash \\",
];

#[test]
fn any_text_passes_quoted_in_one_reply_resolve_or_ask_and_reaches_ac_unchanged() {
    let bin = argc_then_nul_terminated_argv_recorder();
    for (verb, target) in [
        ("reply", &["t-1"][..]),
        ("resolve", &["t-1", "c-1", "d0f1"]),
        ("ask", &["t-1"]),
    ] {
        for body in BODIES {
            for quoted in [single_quoted(body), double_quoted(body)] {
                let command = format!("ac workspace {verb} {} {quoted}", target.join(" "));
                assert!(safe_command(&bash(&command)), "{command}");
                let mut words = vec!["workspace".to_owned(), verb.into()];
                words.extend(target.iter().map(|word| word.to_string()));
                words.push(body.into());
                let expected = vec![words];
                for shell in installed_shells_sh_bash_and_zsh_if_present() {
                    assert_eq!(
                        argv_of_each_ac_run(&shell, &command, bin.path()),
                        Ok(expected.clone()),
                        "{shell:?}: {command}"
                    );
                }
            }
        }
    }
    let literal = "ac workspace reply t '비용은 $5; 확인 (완료)'";
    assert_eq!(
        literal_words_of_one_simple_command(literal).unwrap()[3..],
        ["t", "비용은 $5; 확인 (완료)"]
    );
    assert!(safe_command(&bash(literal)));
    let peer = "ac workspace reply --to thread c1 d1 \"받았다; 다음 단계 (내일)\"";
    assert!(safe_command(&bash(peer)));
    let example = OVERDUE_REPLY_FORM.rsplit_once("for example: ").unwrap().1;
    assert!(
        safe_command(&bash(example)),
        "the stated form passes the gate"
    );
}

#[test]
fn a_second_command_or_any_expansion_beside_the_reply_is_refused() {
    for command in [
        "ac workspace reply x 'y'; rm z",
        "ac workspace reply x \"y\"; rm z",
        "ac workspace reply x y && rm z",
        "ac workspace reply x 'y' | sh",
        "ac workspace reply x 'y' > /tmp/f",
        "ac workspace reply x \"$(id)\"",
        "ac workspace reply x \"`id`\"",
        "ac workspace reply t \"비용은 $5; 확인 (완료)\"",
        "ac workspace reply x $'a'",
        "ac workspace reply x 'y'\nrm z",
        "ac workspace reply x 'unterminated",
        "ac workspace reply x \"unterminated",
        "ac workspace reply x *(e:'touch z':)",
        "ac workspace reply x =ls",
        "ac workspace reply x ~/f",
        "ac workspace reply x 'a' \\\nrm",
        "ac workspace reply x 'a\0'; rm z '",
        "ac workspace show $(whoami)",
        "ac workspace show\nls",
        "ac workspace apply x",
        "echo ac workspace show",
        "/tmp/ac workspace reply x y",
        "AC=1 ac workspace reply x y",
    ] {
        assert!(!safe_command(&bash(command)), "{command:?}");
    }
    assert!(!safe_command(&json!({"tool_name":"Read", "tool_input":{}})));
    assert!(!safe_command(&json!({"tool_name":"Bash", "tool_input":{}})));
}

#[test]
fn every_accepted_reply_with_a_tail_of_four_syntax_characters_runs_ac_once_with_the_lexed_words_in_real_shells()
 {
    let alphabet: Vec<char> = "a한 '\"$`\\;|&()<>\n*?#=~{!".chars().collect();
    let mut tails = vec![String::new()];
    let mut layer = vec![String::new()];
    for _ in 0..4 {
        layer = layer
            .iter()
            .flat_map(|prefix| alphabet.iter().map(move |c| format!("{prefix}{c}")))
            .collect();
        tails.extend(layer.iter().cloned());
    }
    let accepted: Vec<(String, Vec<String>)> = tails
        .iter()
        .map(|tail| format!("ac workspace reply t{tail}"))
        .filter_map(|command| {
            let words = literal_words_of_one_simple_command(&command)?;
            safe_command(&bash(&command)).then_some((command, words))
        })
        .collect();
    assert!(accepted.len() > 3000, "{} accepted", accepted.len());
    let bin = argc_then_nul_terminated_argv_recorder();
    let shells = installed_shells_sh_bash_and_zsh_if_present();
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    let failures: Vec<String> = std::thread::scope(|scope| {
        accepted
            .chunks(accepted.len().div_ceil(workers))
            .map(|chunk| {
                let (bin, shells) = (bin.path(), &shells);
                scope.spawn(move || {
                    let mut failures = Vec::new();
                    for (command, words) in chunk {
                        for shell in shells {
                            let expected = Ok(vec![words[1..].to_vec()]);
                            let observed = argv_of_each_ac_run(shell, command, bin);
                            if observed != expected {
                                failures.push(format!(
                                    "{shell:?} {command:?}: {observed:?} != {expected:?}"
                                ));
                            }
                        }
                    }
                    failures
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .flat_map(|handle| handle.join().unwrap())
            .collect()
    });
    assert!(
        failures.is_empty(),
        "{} disagreements:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
