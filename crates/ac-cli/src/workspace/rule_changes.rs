use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const CASES_PATH: &str = "crates/ac-cli/src/journal/spec";
const CASES_SUPPORTED: &str = "| \"cases\" :: wanted =>";

pub(super) fn question(value: Option<&str>) -> super::Result<String> {
    let text = value.unwrap_or_default().to_owned();
    if text.len() > 65536 {
        return Err("Question rule changes must contain at most 65536 bytes".into());
    }
    Ok(text)
}

pub(super) fn for_options_in(
    options: &[String],
    cwd: &Path,
) -> super::Result<Option<Option<String>>> {
    let Some(inputs) = inputs(options, cwd)? else {
        return Ok(None);
    };
    let Some(filters) = inputs.filters else {
        return Ok(Some(None));
    };
    let Inputs {
        repo, base, commit, ..
    } = inputs;
    let filtered = supports_filters(&repo, base.trim()) && supports_filters(&repo, &commit);
    let before = worktree(&repo, base.trim())?;
    let after = worktree(&repo, &commit)?;
    let before = cases(&before.path, if filtered { &filters } else { &[] })?;
    let after = cases(&after.path, if filtered { &filters } else { &[] })?;
    Ok(Some(render_changes(&before, &after)?))
}

struct Inputs {
    repo: PathBuf,
    base: String,
    commit: String,
    filters: Option<Vec<String>>,
}

fn inputs(options: &[String], cwd: &Path) -> super::Result<Option<Inputs>> {
    let Some(commit) = install_commit(options)? else {
        return Ok(None);
    };
    let repo = git(cwd, &["rev-parse", "--show-toplevel"])?;
    let repo = PathBuf::from(repo.trim());
    let base = git(&repo, &["rev-parse", &format!("{commit}^1")])?;
    let changed = git(
        &repo,
        &[
            "diff",
            "--name-only",
            base.trim(),
            commit,
            "--",
            "crates/ac-cli/src/journal/spec",
            "crates/ac-cli/spec",
        ],
    )?;
    Ok(Some(Inputs {
        repo,
        base,
        commit: commit.to_owned(),
        filters: filters(changed.lines())?,
    }))
}

pub(super) fn has_install_option(options: &[String]) -> bool {
    options
        .iter()
        .filter_map(|option| option.strip_prefix("Install "))
        .any(valid_commit)
}

pub(super) fn prepare(
    db: &rusqlite::Connection,
    root: &Path,
    thread: &str,
    options: &[String],
) -> super::Result<Option<String>> {
    let Some(checkout) = checkout(db, thread, options)? else {
        return Ok(None);
    };
    let table = for_options_in(options, &checkout)?
        .flatten()
        .unwrap_or_default();
    if table.len() > 65536 {
        return Err("Question rule changes must contain at most 65536 bytes".into());
    }
    let commit = install_commit(options)?.ok_or("An installation question must name a commit")?;
    cache_store(root, commit, &table)?;
    Ok(Some(table))
}

pub(super) fn verify(
    db: &rusqlite::Connection,
    root: &Path,
    thread: &str,
    options: &[String],
    supplied: Option<&str>,
) -> super::Result<String> {
    if !has_install_option(options) {
        return question(supplied);
    }
    let Some(checkout) = checkout(db, thread, options)? else {
        return question(supplied);
    };
    let compared = inputs(options, &checkout)?
        .and_then(|inputs| inputs.filters)
        .is_some();
    let expected = if compared {
        let commit =
            install_commit(options)?.ok_or("An installation question must name a commit")?;
        cache_read(root, commit)?.ok_or(
            "The installation rule changes have not been prepared by the server; use workspace ask",
        )?
    } else {
        String::new()
    };
    if expected.len() > 65536 {
        return Err("Question rule changes must contain at most 65536 bytes".into());
    }
    if let Some(text) = supplied
        && text != expected
    {
        return Err("The supplied rule changes do not match the offered commit".into());
    }
    Ok(expected)
}

fn checkout(
    db: &rusqlite::Connection,
    thread: &str,
    options: &[String],
) -> super::Result<Option<PathBuf>> {
    if !has_install_option(options) {
        return Ok(None);
    }
    let super::types::Target::Task { id } = super::threads::target(db, thread)? else {
        return Ok(None);
    };
    let task: Value =
        crate::journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", &id)?;
    let repository = super::landing::supervisor::task_repository(db, &task)?;
    let checkout = super::repositories::checkout(&repository).ok_or_else(|| {
        format!("Cannot check installation rules: repository {repository} has no host checkout")
    })?;
    Ok(Some(checkout))
}

fn cache_store(root: &Path, commit: &str, table: &str) -> super::Result<()> {
    let directory = root.join("rule-changes");
    fs::create_dir_all(&directory)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temporary = directory.join(format!(".{commit}-{}-{stamp}.tmp", std::process::id()));
    fs::write(&temporary, table)?;
    fs::rename(temporary, directory.join(format!("{commit}.md")))?;
    Ok(())
}

fn cache_read(root: &Path, commit: &str) -> super::Result<Option<String>> {
    let path = root.join("rule-changes").join(format!("{commit}.md"));
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

pub(super) fn install_commit(options: &[String]) -> super::Result<Option<&str>> {
    let mut found = options
        .iter()
        .filter_map(|option| option.strip_prefix("Install "))
        .filter(|commit| valid_commit(commit));
    let commit = found.next();
    if found.next().is_some() {
        return Err("An installation question can name only one installed commit".into());
    }
    Ok(commit)
}

fn valid_commit(commit: &str) -> bool {
    commit.len() == 40
        && commit
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn filters<'a>(paths: impl Iterator<Item = &'a str>) -> super::Result<Option<Vec<String>>> {
    let mut selected = Vec::new();
    let mut every = false;
    for path in paths {
        if !path.ends_with(".lean") || path.contains("/generated/") {
            continue;
        }
        if path.starts_with("crates/ac-cli/spec/") {
            every = true;
            break;
        }
        let Some(rest) = path.strip_prefix("crates/ac-cli/src/journal/spec/") else {
            continue;
        };
        let module = rest.split('/').next().unwrap_or(rest);
        let name = match module {
            "Workspace" => "workspace",
            "Publication" => "wiki",
            "Delivery" => "delivery",
            "SourceOrigin" => "origin",
            "Board" => "board",
            "Worker" => "worker",
            "Landing" => "landing",
            "Rotation" => "rotation",
            "Compose" => "compose",
            "Repository" => "repository",
            "Promise" => "promise",
            "Journal" => "journal",
            "Main" | "Emit" => {
                every = true;
                break;
            }
            _ => {
                every = true;
                break;
            }
        };
        selected.push(format!("{name}::"));
    }
    if every {
        return Ok(Some(Vec::new()));
    }
    selected.sort();
    selected.dedup();
    Ok((!selected.is_empty()).then_some(selected))
}

fn supports_filters(repo: &Path, commit: &str) -> bool {
    git(
        repo,
        &[
            "show",
            &format!("{commit}:crates/ac-cli/src/journal/spec/Main.lean"),
        ],
    )
    .is_ok_and(|source| source.contains(CASES_SUPPORTED))
}

struct Worktree {
    repo: PathBuf,
    path: PathBuf,
}

impl Drop for Worktree {
    fn drop(&mut self) {
        if self.path.as_os_str().is_empty() {
            return;
        }
        let _ = git(
            &self.repo,
            &[
                "worktree",
                "remove",
                "--force",
                self.path.to_str().unwrap_or_default(),
            ],
        );
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn worktree(repo: &Path, commit: &str) -> super::Result<Worktree> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("ac-rule-changes-{}-{stamp}", std::process::id()));
    git(
        repo,
        &[
            "worktree",
            "add",
            "--detach",
            "--quiet",
            path.to_str().ok_or("Temporary rule path is not UTF-8")?,
            commit,
        ],
    )?;
    Ok(Worktree {
        repo: repo.to_path_buf(),
        path,
    })
}

fn cases(worktree: &Path, filters: &[String]) -> super::Result<Value> {
    let output = Command::new(lake())
        .args(["exe", "journalspec", "cases"])
        .args(filters)
        .current_dir(worktree.join(CASES_PATH))
        .output()
        .map_err(|error| format!("Cannot run Lean rule samples: {error}"))?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        let tail = error
            .lines()
            .rev()
            .take(12)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n");
        return Err(format!("Cannot compare installed rule samples: {tail}").into());
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("Installed rule samples are not valid JSON: {error}").into())
}

fn lake() -> PathBuf {
    if Command::new("lake").arg("--version").output().is_ok() {
        return "lake".into();
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join(".elan/bin/lake"))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| "lake".into())
}

fn git(cwd: &Path, args: &[&str]) -> super::Result<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|error| format!("Cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    String::from_utf8(output.stdout)
        .map_err(|error| format!("git returned non-UTF-8 text: {error}").into())
}

type Rules = BTreeMap<String, BTreeMap<String, (Vec<Value>, Value)>>;

fn rule_rows(samples: &Value) -> super::Result<Rules> {
    let rules = samples.as_array().ok_or("Rule samples must be an array")?;
    let mut result: Rules = BTreeMap::new();
    for rule in rules {
        let pair = rule.as_array().ok_or("Each sampled rule must be a pair")?;
        let name = pair
            .first()
            .and_then(Value::as_str)
            .ok_or("Sampled rule has no name")?
            .to_string();
        let rows = pair
            .get(1)
            .and_then(Value::as_array)
            .ok_or("Sampled rule has no rows")?;
        let mut indexed: BTreeMap<String, (Vec<Value>, Value)> = BTreeMap::new();
        for row in rows {
            let row = row
                .as_array()
                .ok_or("A sampled rule row must be an array")?;
            let (result, args) = row.split_last().ok_or("A sampled rule row is empty")?;
            let key = serde_json::to_string(args)?;
            if let Some(previous) = indexed.get(&key) {
                if previous.1 != *result {
                    return Err(format!(
                        "Sampled rule {name} has conflicting results for one case"
                    )
                    .into());
                }
                continue;
            }
            indexed.insert(key, (args.to_vec(), result.clone()));
        }
        if let Some(previous) = result.get_mut(&name) {
            for (key, row) in indexed {
                if let Some(old) = previous.get(&key) {
                    if old.1 != row.1 {
                        return Err(format!(
                            "Sampled rule {name} has conflicting results for one case"
                        )
                        .into());
                    }
                } else {
                    previous.insert(key, row);
                }
            }
        } else {
            result.insert(name, indexed);
        }
    }
    Ok(result)
}

fn render_changes(before: &Value, after: &Value) -> super::Result<Option<String>> {
    let before = rule_rows(before)?;
    let after = rule_rows(after)?;
    let mut names = before
        .keys()
        .chain(after.keys())
        .cloned()
        .collect::<Vec<_>>();
    names.sort();
    names.dedup();
    let mut table = String::from("| 규칙 | 경우 | 전 | 후 |\n|---|---|---|---|\n");
    let mut changed = 0;
    for name in names {
        let old = before.get(&name);
        let new = after.get(&name);
        let mut cases = old
            .into_iter()
            .flat_map(BTreeMap::keys)
            .chain(new.into_iter().flat_map(BTreeMap::keys))
            .cloned()
            .collect::<Vec<_>>();
        cases.sort();
        cases.dedup();
        for case in cases {
            let old = old.and_then(|rows| rows.get(&case));
            let new = new.and_then(|rows| rows.get(&case));
            if old.map(|value| &value.1) == new.map(|value| &value.1) {
                continue;
            }
            let args = new
                .or(old)
                .map(|value| value.0.as_slice())
                .unwrap_or_default();
            let before = old
                .map(|value| result_label(&name, &value.1))
                .unwrap_or_else(|| "없음".into());
            let after = new
                .map(|value| result_label(&name, &value.1))
                .unwrap_or_else(|| "없음".into());
            table.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                cell(&rule_label(&name)),
                cell(&case_label(&name, args)),
                cell(&before),
                cell(&after)
            ));
            changed += 1;
        }
    }
    if changed == 0 {
        return Ok(None);
    }
    if table.len() > 60000 {
        return Err("The changed-row table is too large for one installation decision".into());
    }
    Ok(Some(table))
}

fn rule_label(rule: &str) -> String {
    match rule {
        "workspace::judges" => "평가자 자리".into(),
        _ => rule.into(),
    }
}

fn case_label(rule: &str, args: &[Value]) -> String {
    if rule == "workspace::judges" && args.len() == 4 && args.iter().all(|value| value.is_boolean())
    {
        return [
            if args[0].as_bool() == Some(true) {
                "지명된 소비자"
            } else {
                "지명된 소비자 아님"
            },
            if args[1].as_bool() == Some(true) {
                "그 소비자의 메인 재임 이력 있음"
            } else {
                "그 소비자의 메인 재임 이력 없음"
            },
            if args[2].as_bool() == Some(true) {
                "평가자가 현재 메인"
            } else {
                "평가자가 현재 메인 아님"
            },
            if args[3].as_bool() == Some(true) {
                "평가자가 보고자"
            } else {
                "평가자가 보고자 아님"
            },
        ]
        .join(" · ");
    }
    args.iter().map(plain).collect::<Vec<_>>().join(", ")
}

fn result_label(rule: &str, result: &Value) -> String {
    if rule == "workspace::judges"
        && let Some(value) = result.as_bool()
    {
        return if value {
            "평가 가능"
        } else {
            "평가 불가"
        }
        .into();
    }
    plain(result)
}

fn plain(value: &Value) -> String {
    match value {
        Value::Bool(true) => "예".into(),
        Value::Bool(false) => "아니요".into(),
        Value::Null => "없음".into(),
        _ => value.to_string(),
    }
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace(['\r', '\n'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rows(result: bool, extra: bool) -> Value {
        json!([[
            "workspace::judges",
            [
                [true, false, false, false, result],
                [false, true, true, extra, !result]
            ]
        ]])
    }

    #[test]
    fn only_changed_rows_become_the_korean_decision_table() {
        let table = render_changes(&rows(false, true), &rows(true, true))
            .unwrap()
            .unwrap();
        assert!(table.contains("| 평가자 자리 | 지명된 소비자 · 그 소비자의 메인 재임 이력 없음 · 평가자가 현재 메인 아님 · 평가자가 보고자 아님 | 평가 불가 | 평가 가능 |"));
        assert!(table.contains("| 평가자 자리 | 지명된 소비자 아님 · 그 소비자의 메인 재임 이력 있음 · 평가자가 현재 메인 · 평가자가 보고자 | 평가 가능 | 평가 불가 |"));
        assert_eq!(table.lines().count(), 4);
    }

    #[test]
    fn identical_rows_do_not_create_a_decision_table() {
        assert_eq!(
            render_changes(&rows(true, false), &rows(true, false)).unwrap(),
            None
        );
    }

    #[test]
    fn an_unknown_formal_file_compares_every_rule() {
        assert_eq!(
            filters(["crates/ac-cli/src/journal/spec/Workspace.lean"].into_iter()).unwrap(),
            Some(Vec::new())
        );
        assert_eq!(
            filters(["crates/ac-cli/src/journal/spec/Workspace/Seat.lean"].into_iter()).unwrap(),
            Some(vec!["workspace::".into()])
        );
    }

    #[test]
    fn duplicate_sampled_identities_are_refused() {
        let duplicate_case = json!([[
            "workspace::judges",
            [
                [true, false, false, false, false],
                [true, false, false, false, true]
            ]
        ]]);
        assert!(
            render_changes(&duplicate_case, &duplicate_case)
                .unwrap_err()
                .to_string()
                .contains("conflicting results")
        );
        let duplicate_rule = json!([
            ["workspace::judges", [[true, false, false, false, false]]],
            ["workspace::judges", [[true, false, false, false, true]]]
        ]);
        assert!(
            render_changes(&duplicate_rule, &duplicate_rule)
                .unwrap_err()
                .to_string()
                .contains("conflicting results")
        );
    }

    #[test]
    fn an_install_with_no_rule_change_is_checked_not_absent() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "--quiet"]).unwrap();
        git(&repo, &["config", "user.name", "Rule check"]).unwrap();
        git(&repo, &["config", "user.email", "rule-check"]).unwrap();
        git(&repo, &["commit", "--quiet", "--allow-empty", "-m", "Base"]).unwrap();
        git(
            &repo,
            &["commit", "--quiet", "--allow-empty", "-m", "Change"],
        )
        .unwrap();
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        assert_eq!(for_options_in(&["Hold".into()], &repo).unwrap(), None);
        assert_eq!(
            for_options_in(&[format!("Install {}", head.trim()), "Hold".into()], &repo).unwrap(),
            Some(None)
        );
    }

    #[test]
    fn a_real_judge_seat_change_becomes_two_korean_rows() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        git(
            Path::new("."),
            &[
                "clone",
                "--shared",
                "--quiet",
                source.to_str().unwrap(),
                repo.to_str().unwrap(),
            ],
        )
        .unwrap();
        let seat = repo.join("crates/ac-cli/src/journal/spec/Workspace/Seat.lean");
        let before = fs::read_to_string(&seat).unwrap();
        let after = before
            .replace(
                "live && (named || !reporter)",
                "live && (named || reporter)",
            )
            .replace(
                "judges false true true true = false",
                "judges false true true true = true",
            )
            .replace(
                "judges false true true false = true",
                "judges false true true false = false",
            );
        assert_ne!(before, after);
        fs::write(&seat, after).unwrap();
        git(
            &repo,
            &["add", "crates/ac-cli/src/journal/spec/Workspace/Seat.lean"],
        )
        .unwrap();
        let commit = Command::new("git")
            .args([
                "-c",
                "user.name=Rule check",
                "-c",
                "user.email=rule-check",
                "commit",
                "--quiet",
                "-m",
                "Change the judge seat",
            ])
            .current_dir(&repo)
            .status()
            .unwrap();
        assert!(commit.success());
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        let table = for_options_in(&[format!("Install {}", head.trim()), "Hold".into()], &repo)
            .unwrap()
            .unwrap()
            .unwrap();
        let fixture =
            fs::read_to_string(source.join("web/tests/fixtures/judge-rule-changes.md")).unwrap();
        assert_eq!(table, fixture);
        assert_eq!(table.lines().count(), 4);
    }
}
