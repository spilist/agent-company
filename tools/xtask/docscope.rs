use super::{Result, command, output};
use std::path::Path;

pub(super) const DOCS_SCOPE: &str = "documentation-only scope: documentation and structural checks";

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Documents {
    pub base: String,
    pub files: Vec<String>,
}

fn oid(text: &str) -> bool {
    text.len() == 40
        && text.bytes().all(|b| b.is_ascii_hexdigit())
        && text.bytes().any(|b| b != b'0')
}

fn git_in(dir: &Path, args: &[&str]) -> Result<String> {
    output(command("git").current_dir(dir).args(args))
}

pub(super) fn changed(dir: &Path, base: &str, head: &str) -> Result<Vec<String>> {
    if !oid(base) || !oid(head) {
        return Err("Invalid revision".into());
    }
    let paths = output(command("git").current_dir(dir).args([
        "diff",
        "--name-only",
        "-z",
        "--no-renames",
        base,
        head,
        "--",
    ]))?;
    Ok(paths.split_terminator('\0').map(String::from).collect())
}

fn document_path(path: &str) -> bool {
    let Some(name) = path.strip_prefix("docs/design/reviews/") else {
        return false;
    };
    !name.contains('/')
        && !name.starts_with('.')
        && matches!(
            Path::new(name).extension().and_then(|ext| ext.to_str()),
            Some("md" | "yaml" | "yml")
        )
        && ![".spec.md", ".fixture.md", ".test.md"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
}

fn clear_at(dir: &Path, head: &str, files: &[String]) -> bool {
    let mut args = vec!["grep", "-q", "-F"];
    for path in files {
        args.push("-e");
        args.push(path);
    }
    args.extend([head, "--", "."]);
    command("git")
        .current_dir(dir)
        .args(&args)
        .status()
        .ok()
        .and_then(|status| status.code())
        == Some(1)
}

fn independent_heads(dir: &Path, heads: &[&str], files: &[String]) -> bool {
    !files.is_empty()
        && files.iter().all(|path| document_path(path))
        && heads.iter().all(|head| clear_at(dir, head, files))
}

pub(super) fn independent(dir: &Path, head: &str, files: &[String]) -> bool {
    independent_heads(dir, &[head], files)
}

pub(super) fn documents(dir: &Path, base: &str, head: &str) -> Result<Option<Documents>> {
    let files = changed(dir, base, head)?;
    if independent(dir, head, &files) {
        Ok(Some(Documents {
            base: base.to_owned(),
            files,
        }))
    } else {
        Ok(None)
    }
}

pub(super) fn local(dir: &Path, clean: bool) -> Result<Option<Documents>> {
    if !clean {
        return Ok(None);
    }
    let head = git_in(dir, &["rev-parse", "HEAD"])?;
    let Ok(base) = git_in(dir, &["merge-base", "origin/main", "HEAD"]) else {
        return Ok(None);
    };
    let Ok(main) = git_in(dir, &["rev-parse", "origin/main"]) else {
        return Ok(None);
    };
    let files = changed(dir, &base, &head)?;
    if independent_heads(dir, &[head.as_str(), main.as_str()], &files) {
        Ok(Some(Documents { base, files }))
    } else {
        Ok(None)
    }
}

pub(super) fn verify_docs_only() -> Result {
    if super::slot()? {
        super::prepare::own_tools()?;
        super::prepare::tools_share()?;
    }
    super::pins::docs_versions()?;
    super::verify_run::verify_docs(false)
}

pub(super) fn cases() -> Result {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let git = |args: &[&str]| git_in(dir, args);
    git(&["init", "-q"])?;
    let commit = |paths: &[(&str, &str)]| -> Result<String> {
        for (path, content) in paths {
            let file = dir.join(path);
            std::fs::create_dir_all(file.parent().unwrap())?;
            std::fs::write(file, content)?;
        }
        git(&["add", "."])?;
        git(&[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=docscope@localhost",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "change",
        ])?;
        git(&["rev-parse", "HEAD"])
    };
    let base = commit(&[
        (
            "src/code.rs",
            "docs/design/reviews/consumed.md .github/ISSUE_TEMPLATE/Design.md docs/design/reviews/generated.md",
        ),
        (
            ".agents/config.yaml",
            "reference: docs/design/reviews/config-input.md",
        ),
        (
            "crates/contract.md",
            "reference: docs/design/reviews/markdown-consumed.md",
        ),
        (
            "docs/design/evidence/data.json",
            "{\"reference\":\"docs/design/reviews/json-consumed.md\"}",
        ),
    ])?;
    let from_base = |paths: &[(&str, &str)]| -> Result<String> {
        git(&["checkout", "--detach", &base])?;
        commit(paths)
    };
    git(&["update-ref", "refs/remotes/origin/main", &base])?;
    from_base(&[("docs/adr/New Decision.md", "ordinary record")])?;
    assert_eq!(local(dir, true)?, None);
    let docs = from_base(&[
        ("docs/design/reviews/Fixture.md", "text"),
        ("docs/design/reviews/owner.yaml", "name: owner"),
    ])?;
    assert_eq!(
        documents(dir, &base, &docs)?,
        Some(Documents {
            base: base.clone(),
            files: vec![
                "docs/design/reviews/Fixture.md".into(),
                "docs/design/reviews/owner.yaml".into(),
            ],
        })
    );

    assert_eq!(local(dir, false)?, None);
    assert_eq!(
        local(dir, true)?,
        Some(Documents {
            base: base.clone(),
            files: vec![
                "docs/design/reviews/Fixture.md".into(),
                "docs/design/reviews/owner.yaml".into(),
            ],
        })
    );
    let main_consumer = from_base(&[("src/consumer.rs", "docs/design/reviews/Fixture.md")])?;
    git(&["update-ref", "refs/remotes/origin/main", &main_consumer])?;
    git(&["checkout", "--detach", &docs])?;
    assert_eq!(local(dir, true)?, None);
    git(&["update-ref", "refs/remotes/origin/main", &base])?;
    for (paths, expected) in [
        (&[("src/new.rs", "code")][..], false),
        (
            &[
                ("docs/design/reviews/More.md", "text"),
                ("src/mixed.rs", "code"),
            ],
            false,
        ),
        (&[("docs/design/reviews/consumed.md", "text")], false),
        (&[("docs/design/reviews/generated.md", "template")], false),
        (
            &[("docs/design/reviews/markdown-consumed.md", "text")],
            false,
        ),
        (&[("docs/design/reviews/json-consumed.md", "text")], false),
        (&[("AGENTS.md", "instructions")], false),
        (&[("README.md", "readme")], false),
        (&[("docs/Guide.md", "text")], false),
        (&[("docs/design/Fixture.md", "text")], false),
        (&[(".agents/example-adapter.yaml", "version: 1")], false),
        (&[(".agents/skills/example/SKILL.md", "text")], false),
        (&[(".agents/other.yaml", "config")], false),
        (&[("docs/design/reviews/nested/Note.md", "text")], false),
        (&[("docs/design/reviews/.hidden.md", "text")], false),
        (&[("docs/design/reviews/config-input.md", "text")], false),
        (&[(".github/ISSUE_TEMPLATE/Design.md", "template")], false),
        (&[(".github/workflows/verify.yml", "workflow")], false),
        (&[(".github/actions/x/action.yml", "action")], false),
        (&[(".github/dependabot.yml", "automation")], false),
        (&[(".github/.hidden.md", "hidden")], false),
        (&[("docs/adr/.review-note.md", "hidden")], false),
        (&[("docs/design/reviews/index.json", "{}")], false),
    ] {
        let head = from_base(paths)?;
        assert_eq!(
            documents(dir, &base, &head)?.is_some(),
            expected,
            "{paths:?}"
        );
    }
    assert_eq!(documents(dir, &base, &base)?, None);
    assert!(documents(dir, &base, "bad").is_err());
    assert!(documents(dir, "bad", &docs).is_err());
    Ok(())
}
