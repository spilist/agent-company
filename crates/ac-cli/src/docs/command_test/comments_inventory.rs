use super::fixture::Tree;
use std::path::Path;

const RUST: &str = "// why\nfn a() {}\n/// what\nfn b() {}\n";
const SCRIPT: &str = "// note\nexport const x = 1;\n";
const PAGE: &str = "<script lang=\"ts\">\n  let x = 1;\n</script>\n<p>{x}</p>\n";

fn tree(root: &Path) -> Tree<'_> {
    let tree = Tree(root);
    tree.write("docs/design/placeholder.txt", "x\n");
    tree.write("a.rs", RUST);
    tree.write("web/src/x.ts", SCRIPT);
    tree.write("web/src/P.svelte", PAGE);
    let (passed, _) = tree.run();
    assert!(
        !passed,
        "a checkout without readable git history is refused"
    );
    tree.git(&["init"]);
    tree.git(&["add", "-A"]);
    tree.git(&["commit", "-m", "base"]);
    tree.git(&["tag", "base"]);
    tree.git(&["update-ref", "refs/remotes/origin/main", "base"]);
    tree.git(&["commit", "--allow-empty", "-m", "branch"]);
    tree
}

#[test]
fn remaining_comment_list_shows_unchanged_files_and_shrinks() {
    let dir = tempfile::tempdir().unwrap();
    let tree = tree(dir.path());
    let (passed, stdout) = tree.run();
    assert!(passed, "{stdout}");
    assert!(stdout.contains("comments: rust 1 lines, rust-doc 1 lines, web 1 lines in 2 files; remaining list: ac docs check --profile files --lengths --comments docs"));
    let rows = |tree: &Tree<'_>| {
        let (passed, stdout) = tree.run_options("", &["--comments"]);
        assert!(passed, "{stdout}");
        stdout
    };
    let stdout = rows(&tree);
    for row in ["a.rs\trust\t1", "a.rs\trust-doc\t1", "web/src/x.ts\tweb\t1"] {
        assert!(stdout.lines().any(|line| line == row), "{row}: {stdout}");
    }
    assert_eq!(
        stdout.lines().filter(|line| line.contains('\t')).count(),
        3,
        "{stdout}"
    );
    tree.write("a.rs", "fn a() {}\n/// what\nfn b() {}\n");
    let stdout = rows(&tree);
    assert!(stdout.contains("comments: rust 0 lines, rust-doc 1 lines, web 1 lines in 2 files"));
    assert!(!stdout.lines().any(|line| line == "a.rs\trust\t1"));
    assert!(stdout.lines().any(|line| line == "a.rs\trust-doc\t1"));
    tree.write("a.rs", "fn a() {}\nfn b() {}\n");
    let stdout = rows(&tree);
    assert!(stdout.contains("comments: rust 0 lines, rust-doc 0 lines, web 1 lines in 1 files"));
    assert!(!stdout.lines().any(|line| line.starts_with("a.rs\t")));
    tree.write("a.rs", "// again\nfn a() {}\nfn b() {}\n");
    let (passed, stdout) = tree.run_options("", &["--comments"]);
    assert!(!passed && stdout.contains("a.rs [comment.new]"), "{stdout}");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .current_dir(dir.path())
        .env("GITHUB_EVENT_NAME", "")
        .args(["docs", "graph", "--comments", "docs"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(text.contains("--comments requires --lengths"), "{text}");
}

#[test]
fn remaining_comment_list_escapes_delimiter_paths() {
    let dir = tempfile::tempdir().unwrap();
    let tree = Tree(dir.path());
    tree.write("docs/design/placeholder.txt", "x\n");
    tree.write("a\tb.rs", "// why\n/// what\nfn a() {}\n");
    tree.write("web/src/c\nd.ts", "// why\nexport const x = 1;\n");
    tree.write("back\\slash.rs", "// why\nfn a() {}\n");
    tree.write("cr\rname.rs", "// why\nfn a() {}\n");
    tree.git(&["init"]);
    tree.git(&["add", "-A"]);
    tree.git(&["commit", "-m", "base"]);
    tree.git(&["tag", "base"]);
    tree.git(&["update-ref", "refs/remotes/origin/main", "base"]);
    tree.git(&["commit", "--allow-empty", "-m", "branch"]);
    let rows = |stdout: &str| {
        let mut lines: Vec<String> = stdout
            .lines()
            .filter(|line| line.matches('\t').count() == 2)
            .map(str::to_owned)
            .collect();
        lines.sort();
        lines
    };
    let (passed, stdout) = tree.run_options("", &["--comments"]);
    assert!(passed, "{stdout}");
    assert_eq!(
        rows(&stdout),
        vec![
            "a\\tb.rs\trust\t1",
            "a\\tb.rs\trust-doc\t1",
            "back\\\\slash.rs\trust\t1",
            "cr\\rname.rs\trust\t1",
            "web/src/c\\nd.ts\tweb\t1",
        ],
        "{stdout}"
    );
    tree.write("a\tb.rs", "fn a() {}\n/// what\nfn b() {}\n");
    let (passed, stdout) = tree.run_options("", &["--comments"]);
    assert!(passed, "{stdout}");
    assert!(
        stdout
            .lines()
            .any(|line| line == "a\\tb.rs: 1 -> 0 rust comment lines"),
        "{stdout}"
    );
    assert_eq!(
        rows(&stdout),
        vec![
            "a\\tb.rs\trust-doc\t1",
            "back\\\\slash.rs\trust\t1",
            "cr\\rname.rs\trust\t1",
            "web/src/c\\nd.ts\tweb\t1",
        ],
        "{stdout}"
    );
    assert!(!stdout.contains("phantom"));
}
