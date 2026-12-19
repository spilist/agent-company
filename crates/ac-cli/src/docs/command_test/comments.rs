use std::{fs, path::Path, process::Command};

struct Tree<'a>(&'a Path);

impl Tree<'_> {
    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn git(&self, args: &[&str]) {
        let output = Command::new("git")
            .current_dir(self.0)
            .args(["-c", "user.name=Test", "-c", "user.email=test"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}");
    }

    fn run(&self) -> (bool, String) {
        self.run_in("")
    }

    fn run_in(&self, folder: &str) -> (bool, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .current_dir(self.0.join(folder))
            .env("GITHUB_EVENT_NAME", "")
            .args(["docs", "check", "--profile", "files", "--lengths", "docs"])
            .output()
            .unwrap();
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    }

    fn refused(&self, fragment: &str) {
        let (passed, stdout) = self.run();
        assert!(!passed && stdout.contains(fragment), "{fragment}: {stdout}");
    }

    fn refused_cases(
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

    fn accepted(&self, case: &str) {
        let (passed, stdout) = self.run();
        assert!(passed, "{case}: {stdout}");
    }
}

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
fn a_new_rust_comment_is_refused_and_annotations_pass() {
    let dir = tempfile::tempdir().unwrap();
    let tree = tree(dir.path());
    let (passed, stdout) = tree.run();
    assert!(passed, "{stdout}");
    assert!(stdout.contains("comments: rust 1 lines, rust-doc 1 lines, web 1 lines"));

    tree.write("a.rs", &format!("{RUST}fn c() {{}} // again\n"));
    tree.refused("a.rs [comment.new] 1 rust comment lines that no changed file held before, the first being `// again`");
    tree.git(&["commit", "-am", "committed"]);
    tree.refused("the first being `// again`");
    tree.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    tree.refused("comment record unavailable");
    tree.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    tree.refused("the first being `// again`");
    tree.git(&["update-ref", "refs/remotes/origin/main", "base"]);

    for (text, kind) in [
        ("// other\nfn a() {}\n/// what\nfn b() {}\n", "rust"),
        ("/// why\nfn a() {}\n/// what\nfn b() {}\n", "rust-doc"),
        ("/** what\n more */\nfn b() {}\n", "rust-doc"),
    ] {
        tree.write("a.rs", text);
        tree.refused(&format!(
            "a.rs [comment.new] {} {kind} comment lines",
            if kind == "rust-doc" && text.starts_with("/**") {
                2
            } else {
                1
            }
        ));
    }
    tree.write("a.rs", RUST);
    let attributes = [
        "#[doc = \"why\"]",
        "# [doc = \"why\"]",
        "#! [doc = \"why\"]",
        "#[cfg_attr(all(), doc = \"why\")]",
        "#[allow(dead_code, reason = \"why\")]",
        "#[r#doc = \"why\"]",
        "#[allow(dead_code, r#reason = \"why\")]",
        "#[doc /* comment */ = \"why\"]",
        "# /* comment */ [doc = \"why\"]",
        "#[doc = concat!(\"why\")]",
        "#[doc = include_str!(\"contract.md\")]",
    ];
    tree.refused_cases(
        "rust-comment-cases",
        "rs",
        attributes.map(|attribute| {
            (
                format!("{attribute}\nfn b() {{}}\n"),
                "1 rust-doc comment lines".to_owned(),
            )
        }),
    );
    tree.write(
        "a.rs",
        &format!(
            "{RUST}#[allow(dead_code)]\n#[doc(hidden)]\n#[cases(&[1, 2], r#\"[\"#)]\nfn t() {{\n    log(1, reason = 2)\n}}\nfn ñ() -> (char, char, char, &'static str, &'static str) {{\n    ('\"', '\\'', 'é', \"// no\", r##\"\"# /* no */\"##)\n}}\n"
        ),
    );
    tree.accepted("attributes and comment markers inside literals");
    tree.write(
        "a.rs",
        &format!("{RUST}#[allow(dead_code) // inside\n] fn c() {{}}\n"),
    );
    tree.refused("a.rs [comment.new] 1 rust comment lines");

    tree.write("a.rs", "fn a() {}\nfn b() {}\n");
    tree.write("b.rs", "    // why\nfn c() {}\n/// what\nfn d() {}\n");
    tree.accepted("comments moved unchanged into a new file");
    tree.write("a.rs", RUST);
    tree.refused("b.rs [comment.new] 1 rust comment lines");
    fs::remove_file(dir.path().join("b.rs")).unwrap();
    tree.write("a_generated.rs", "// handwritten\n");
    tree.refused("a_generated.rs [comment.new] 1 rust comment lines");
    fs::remove_file(dir.path().join("a_generated.rs")).unwrap();
    tree.write("sub/generated.rs", "// emitted\n");
    tree.write("vendor/dep/lib.rs", "// upstream\n");
    tree.accepted("generated and vendored source");
    tree.write("a.rs", "fn a() {}\nfn b() {}\n");
    tree.accepted("fewer comments");
}

#[test]
fn a_new_web_comment_is_refused_through_typescript_and_svelte_tokenizers() {
    let dir = tempfile::tempdir().unwrap();
    let tree = tree(dir.path());
    tree.write(
        "web/src/x.ts",
        "// note\n/// <reference path=\"x\" />\n/// <reference path='x' />\n/// <reference path = \"x\" />\n/// <reference types=\"node\" resolution-mode=\"import\" />\n/// <reference path=\"x\" preserve=\"true\" />\n/// <REFERENCE types=\"node\" />\n// @ts-expect-error\n// @ts-expect-error: reason\n// @ts-ignore because\n// @ts-ignoreWhy\n/// @ts-ignore\n/// @ts-check: reason\n// @ts-check: reason\n// @ts-nocheck: reason\n// @TS-CHECK: reason\n// @TS-NOCHECK: reason\n/** @ts-ignore */\n/** @ts-expect-error */\n/**\n\n * @ts-ignore */\n/* @ts-ignore */\n/*\n * @ts-ignore */\n/**\n * @ts-expect-error */\n/*** @ts-ignore */\n/*\n@ts-expect-error */\n/*\n@vite-ignore\n*/\n/* @vite-ignore */\n// oxlint-disable-next-line no-console, no-alert\n// oxlint-disable-next-line no-console,no-alert\n// eslint-disable-next-line no-console\n// eslint-disable no-console -- reason\n/* eslint-enable */\n/*\n oxlint-disable no-console */\n/* oxlint-disable no-console\n */\n/* oxlint-disable\n no-console */\n/*\n oxlint-disable\n no-console */\n/* oxlint-disable\n no-console,\n no-alert */\n/* oxlint-disable no-console\n\n */\n/* eslint-disable\n no-console */\n/*\n eslint-disable no-console,\n no-alert\n*/\n/*\n eslint-disable no-console\n -- because\n*/\nconst r = /[//]/;\nconst s = \"/* not */\";\nconst t = `// not ${{'/* no */'}}`;\nexport const z = 1;\n",
    );
    tree.refused("web/src/x.ts [comment.new]");
    tree.write(
        "web/src/x.ts",
        "/// <reference path=\"x\" />\n/// <reference types=\"node\" resolution-mode=\"import\" preserve=\"true\" />\n/// <reference lib=\"dom\" />\n/// <reference no-default-lib=\"true\" />\n// @ts-expect-error\n// @ts-ignore\n// @ts-check\n// @ts-nocheck\n// @TS-CHECK\n/* @ts-ignore */\n/*\n@vite-ignore\n*/\n// oxlint-disable-next-line no-console, no-alert\n// eslint-disable-next-line no-console\n/* eslint-enable */\n/*\n oxlint-disable no-console,\n no-alert */\nconst r = /[//]/;\nconst s = \"/* not */\";\nconst t = `// not ${{'/* no */'}}`;\nexport const z = 1;\n",
    );
    tree.accepted("typescript directives and literals");

    tree.write("web/src/x.ts", SCRIPT);
    let additions = [
        ("// two", "// two"),
        ("/* two */", "/* two */"),
        ("const r = /[//]/; // two", "// two"),
        ("const s = \"// not\"; // two", "// two"),
        ("const t = `// not ${x} // no`; // two", "// two"),
        ("const t = `${x /* two */}`", "/* two */"),
        ("function f() {}\n/\"/.test(\"x\"); // two", "// two"),
        ("const 값 = 1; const y = 값 / 2; // two", "// two"),
        ("const of = 4; const y = of / 2; // two", "// two"),
        ("const async = 4; const y = async / 2; // two", "// two"),
        (
            "// @recovery Nothing is kept.",
            "// @recovery Nothing is kept.",
        ),
        ("/* @ts-ignore\n and why */", "/* @ts-ignore"),
        ("/* @ts-ignore\n */", "/* @ts-ignore"),
        ("// @vite-ignore", "// @vite-ignore"),
        ("// @ts-check: reason", "// @ts-check: reason"),
        ("// @ts-nocheck: reason", "// @ts-nocheck: reason"),
        ("// @ts-ignore because", "// @ts-ignore because"),
        ("/* @ts-ignore because */", "/* @ts-ignore because */"),
        (
            "// eslint-disable no-console -- reason",
            "// eslint-disable no-console -- reason",
        ),
        ("// oxlint-disable -- reason", "// oxlint-disable -- reason"),
        ("// eslint-disable --reason", "// eslint-disable --reason"),
        (
            "// oxlint-disable-next-line no-debugger--reason",
            "// oxlint-disable-next-line no-debugger--reason",
        ),
        (
            "/* eslint-disable no-debugger--reason */",
            "/* eslint-disable no-debugger--reason */",
        ),
        (
            "/* eslint-enable --\n any explanation\n */",
            "/* eslint-enable --",
        ),
        ("// oxlint-enable-line why", "// oxlint-enable-line why"),
        (
            "// oxlint-enable-next-line why",
            "// oxlint-enable-next-line why",
        ),
        ("// eslint-enable-line why", "// eslint-enable-line why"),
        (
            "/// <reference path=\"x\" />",
            "/// <reference path=\"x\" />",
        ),
        (
            "/// <reference path=\"a.ts\" preserve=\"true\" extra",
            "/// <reference path=\"a.ts\" preserve=\"true\" extra",
        ),
    ];
    let references = [
        "/// <reference types=\"node\" explanation=\"the profile has no limit reading\" />",
        "/// <reference explanation=\"the profile has no limit reading\" />",
        "/// <reference path=\"x\" types=\"node\" />",
        "/// <reference types=\"node\" resolution-mode=\"invalid\" />",
        "/// <reference lib=\"dom\" resolution-mode=\"import\" />",
        "/// <reference no-default-lib=\"true\" types=\"node\" />",
        "/// <reference preserve=\"false\" path=\"x\" />",
    ];
    tree.refused_cases(
        "web/src/comment-cases",
        "ts",
        additions
            .into_iter()
            .map(|(added, first)| (format!("export const x = 1;\n{added}\n"), first))
            .chain([
                (
                    "// @ts-check because\nexport const x = 1;\n".to_owned(),
                    "// @ts-check because",
                ),
                (
                    "//\u{85}@ts-ignore\nexport const x = 1;\n".to_owned(),
                    "//\u{85}@ts-ignore",
                ),
            ])
            .chain(
                references
                    .map(|reference| (format!("{reference}\nexport const x = 1;\n"), reference)),
            )
            .map(|(source, first)| (source, format!("the first being `{first}`"))),
    );
    tree.write(
        "web/src/x.ts",
        "export const x = 1;\n/** why */\n/** two */\n",
    );
    tree.refused("web/src/x.ts [comment.new] 2 web comment lines");
    tree.write("web/src/x.ts", &format!("{SCRIPT}// two\n"));
    tree.write("web/docs/placeholder.txt", "x\n");
    let (passed, stdout) = tree.run_in("web");
    assert!(
        !passed && stdout.contains("src/x.ts [comment.new] 1 web"),
        "{stdout}"
    );
    tree.write("web/src/x.ts", &format!("{SCRIPT}export const y = 2;\n"));
    let (passed, stdout) = tree.run_in("web");
    assert!(passed, "{stdout}");
    tree.write("web/src/x.ts", SCRIPT);

    tree.write(
        "web/src/P.svelte",
        &format!("{PAGE}<!-- svelte-ignore a11y_autofocus a11y_no_static_element_interactions -->\n<!-- svelte-ignore a11y_autofocus\n-->\n<!--\n  svelte-ignore a11y_autofocus\n-->\n<!-- svelte-ignore a11y_autofocus, -->\n<!-- svelte-ignore\n  a11y_autofocus -->\n<!--\n  svelte-ignore\n  a11y_autofocus\n-->\n<!--\n  svelte-ignore a11y_autofocus\n\n-->\n<!-- svelte-ignore a11y_autofocus,\n a11y_no_static_element_interactions -->\n<a href=\"https://x\">x</a>\n"),
    );
    tree.refused("web/src/P.svelte [comment.new]");
    tree.write(
        "web/src/P.svelte",
        &format!("{PAGE}<!-- svelte-ignore a11y_autofocus, a11y_no_static_element_interactions -->\n<!-- svelte-ignore a11y_autoFocus\n-->\n<!--\n  svelte-ignore a11y_autofocus\n-->\n<!-- svelte-ignore a11y_autofocus, -->\n<!-- svelte-ignore\n  a11y_autofocus -->\n<!--\n  svelte-ignore\n  a11y_autofocus\n-->\n<!-- svelte-ignore a11y_autofocus,\n a11y_no_static_element_interactions -->\n<a href=\"https://x\">x</a>\n"),
    );
    tree.accepted("a svelte directive and a link");
    tree.write("web/src/P.svelte", PAGE);
    let svelte_cases = [
        "<!-- why -->\n<p>x</p>\n".to_owned(),
        "<!-- svelte-ignore -->\n<p>x</p>\n".to_owned(),
        "<!--svelte-ignore-->\n<p>x</p>\n".to_owned(),
        "<!-- svelte-ignore a11y_autofocus a11y_no_static_element_interactions -->\n<p>x</p>\n"
            .to_owned(),
        "<!-- svelte-ignore a11y_autofocus the profile has no limit reading -->\n<p>x</p>\n"
            .to_owned(),
        "<!-- svelte-ignore a11y_autofocus , why -->\n<p>x</p>\n".to_owned(),
        "<!-- svelte-ignore a11y_autofocus/why -->\n<p>x</p>\n".to_owned(),
        "<!-- svelte-ignore\u{85}a11y_autofocus -->\n<p>x</p>\n".to_owned(),
        "<script lang=\"ts\">\n  let x = 1;\n  // why\n</script>\n<p>{x}</p>\n".to_owned(),
        "<script lang=\"ts\">\n  let x = 1;\n  /* why */\n</script>\n<p>{x}</p>\n".to_owned(),
        "<style>\n  /* why */\n</style>\n<p>x</p>\n".to_owned(),
        "<script lang=\"ts\">\n  let x = 1;\n</script>\n<div>{x /* why */}</div>\n".to_owned(),
        "<style>p{background:url(\"a\" /* keep this fallback */)}</style>\n<p>x</p>\n".to_owned(),
        "<script>\n  // svelte-ignore non_reactive_update because\n  let x = 1;\n</script>\n<p>{x}</p>\n".to_owned(),
        "<script>\n  /* svelte-ignore non_reactive_update because */\n  let x = 1;\n</script>\n<p>{x}</p>\n".to_owned(),
        "<script>\n  let x = 1;\n  // svelte-ignore non_reactive_update\n</script>\n<p>{x}</p>\n".to_owned(),
        "<script lang=\"ts\">\n  let x = $state(1);\n  // svelte-ignore state_referenced_locally\n  type T = number;\n  let y = x;\n  x++;\n</script>\n<p>{y}</p>\n".to_owned(),
        "<style>\u{feff}p{color:red;/* keep */}</style>\n<p>x</p>\n".to_owned(),
        "<style>p{background:50%url(\"a\" /* keep */)}</style>\n<p>x</p>\n".to_owned(),
        "<style>p{background:50%url(/icons/*/x); color:red; /* second */}</style>\n<p>x</p>\n".to_owned(),
        "<style>p{--x:#url(/* keep this fallback */);}</style>\n<p>x</p>\n".to_owned(),
        "<style>p{--x:@url(/* keep this fallback */);}</style>\n<p>x</p>\n".to_owned(),
        "<style>p{--x:\\/*abc /* keep this fallback */}</style>\n<p>x</p>\n".to_owned(),
        "<style>p{--x:x\\61 u\\72l(/* keep this fallback */)}</style>\n<p>x</p>\n".to_owned(),
        "<svelte:head><script>/* why */ console.log(1)</script></svelte:head>\n".to_owned(),
        "<svelte:head><script type=\"application/x-javascript\">// why\nconsole.log(1)</script></svelte:head>\n".to_owned(),
        "<svelte:head><script type=\"module\">\nawait /\\d/.test(\"x\"); // why\n</script></svelte:head>\n".to_owned(),
        "<svelte:head><script type={\"module\"}>\nimport \"x\"; // why\n</script></svelte:head>\n".to_owned(),
        "<svelte:head><script>\n// why\nconst x = ;\n</script></svelte:head>\n".to_owned(),
    ];
    tree.refused_cases(
        "web/src/comment-cases",
        "svelte",
        svelte_cases.map(|source| (source, "1 web comment lines".to_owned())),
    );
    tree.write(
        "web/src/P.svelte",
        "<svelte:head><script type=\"text/javascript\">\n--> `\n// why\n--> `\n1 + 2\n</script></svelte:head>\n",
    );
    tree.refused("web/src/P.svelte [comment.new] 3 web comment lines");
    tree.write(
        "web/src/P.svelte",
        "<svelte:head><script type=\"module\">\nawait /[//]/.test(\"x\");\n</script></svelte:head>\n",
    );
    tree.accepted("a regular expression after await");
    tree.write(
        "web/src/P.svelte",
        "<style>p{background:url(\"/* not a comment */\")}</style>\n<p>x</p>\n",
    );
    tree.accepted("a CSS comment marker inside a URL string");
    for text in [
        "<style>p{background:50%url(/icons/*v*/x)}</style>\n<p>x</p>\n",
        "<style>p{background:50%url(/icons/*/x)}</style>\n<p>x</p>\n",
        "<style>p{background:50%u\\72l(/icons/*v*/x)}</style>\n<p>x</p>\n",
        "<style>p{background:50%u\\72\tl(/icons/*v*/x)}</style>\n<p>x</p>\n",
        "<style>\u{feff}p{background:50%url(/icons/*v*/x)}</style>\n<p>x</p>\n",
        "<style>p{--x:\\/* keep this fallback */}</style>\n<p>x</p>\n",
    ] {
        tree.write("web/src/P.svelte", text);
        tree.accepted("CSS comment markers inside an unquoted URL literal");
    }
    tree.write(
        "web/src/P.svelte",
        "\u{feff}\u{feff}<!-- svelte-ignore a11y_autofocus -->\n<input autofocus />\n",
    );
    tree.accepted("a svelte directive after two BOMs");
    for text in [
        "<script>\n  // svelte-ignore non_reactive_update\n  let x = 1;\n</script>\n<p>{x}</p>\n",
        "<script>\n  /* svelte-ignore non_reactive_update */\n  let x = 1;\n</script>\n<p>{x}</p>\n",
        "<script>\n  // svelte-ignore a11y_autofocus, a11y_no_static_element_interactions\n  let x = 1;\n</script>\n<p>{x}</p>\n",
        "<script>\n  /* svelte-ignore a11y_autofocus, a11y_no_static_element_interactions */\n  let x = 1;\n</script>\n<p>{x}</p>\n",
        "<script>\n  let x = 0;\n  // svelte-ignore state_referenced_locally\n  let y = x;\n</script>\n<p>{y}</p>\n",
        "<script>\n  let x = 0;\n  /* svelte-ignore state_referenced_locally */\n  let y = x;\n</script>\n<p>{y}</p>\n",
        "\u{feff}<script>\n  /* svelte-ignore state_referenced_locally */\n  let x = $state(0);\n  let y = x;\n</script>\n<p>{y}</p>\n",
    ] {
        tree.write("web/src/P.svelte", text);
        tree.accepted("a leading Svelte script annotation");
    }
    tree.write(
        "web/src/P.svelte",
        "<script lang=\"ts\">\n  // @ts-expect-error\n  // @ts-check\n  /// <reference path=\"x\" />\n  let y = 1;\n</script>\n<p>{y}</p>\n",
    );
    tree.accepted("script directives");
    tree.write(
        "web/src/P.svelte",
        "\u{feff}<script lang=\"ts\">\n  // @ts-check\n  /// <reference path=\"x\" />\n  let y = 1;\n</script>\n<p>{y}</p>\n",
    );
    tree.accepted("BOM-prefixed script directives");
    tree.write(
        "web/src/A.svelte",
        "<script lang=\"ts\">\n  let x = 1;\n  /// <reference path=\"x\" />\n</script>\n<p>{x}</p>\n",
    );
    tree.refused("web/src/A.svelte [comment.new] 1 web comment lines");
    fs::remove_file(dir.path().join("web/src/A.svelte")).unwrap();
    tree.write("web/src/P.svelte", PAGE);
    tree.write(
        "web/src/B.svelte",
        "<style>\u{feff}p{color:red;/* keep */}</style>\n<p>x</p>\n",
    );
    tree.git(&["add", "web/src/B.svelte"]);
    tree.git(&["commit", "-m", "style baseline", "--", "web/src/B.svelte"]);
    tree.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    tree.write(
        "web/src/B.svelte",
        "<style>\u{feff}p{color:red; /* keep */}</style>\n<p>x</p>\n",
    );
    tree.git(&["add", "web/src/B.svelte"]);
    tree.git(&["commit", "-m", "style candidate", "--", "web/src/B.svelte"]);
    tree.accepted("a BOM style comment keeps its identity across whitespace");
    fs::remove_file(dir.path().join("web/src/B.svelte")).unwrap();
    tree.git(&["update-ref", "refs/remotes/origin/main", "base"]);
    tree.write(
        "web/src/C.svelte",
        "\u{feff}\u{feff}<script>\n// use provider 1\nlet x = 1;\n</script>\n<p>{x}</p>\n",
    );
    tree.git(&["add", "web/src/C.svelte"]);
    tree.git(&[
        "commit",
        "-m",
        "second BOM baseline",
        "--",
        "web/src/C.svelte",
    ]);
    tree.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    tree.write(
        "web/src/C.svelte",
        "\u{feff}\u{feff}<script>\n// use provider 12\nlet x = 1;\n</script>\n<p>{x}</p>\n",
    );
    tree.git(&["add", "web/src/C.svelte"]);
    tree.git(&[
        "commit",
        "-m",
        "second BOM candidate",
        "--",
        "web/src/C.svelte",
    ]);
    tree.refused("the first being `// use provider 12`");
    fs::remove_file(dir.path().join("web/src/C.svelte")).unwrap();
    tree.git(&["update-ref", "refs/remotes/origin/main", "base"]);
    tree.write("web/src/new.cjs", "// why\n");
    tree.write("web/src/new.mts", "// why\n");
    tree.write("web/src/page.html", "<!-- why -->\n");
    tree.write("web/style.css", "/* why */\n");
    tree.write("web/tests/x.ts", "// why\n");
    tree.write("web/src/app.tsx", "// why\n");
    tree.write("web/src/tag.jsx", "// why\n");
    tree.write("config.yml", "# why\n");
    tree.write("question.sql", "-- why\n");
    tree.write("script.sh", "# why\n");
    tree.write("logic.lean", "-- why\n");
    tree.accepted("comments outside the narrowed languages are unread");
    for name in [
        "web/src/new.cjs",
        "web/src/new.mts",
        "web/src/page.html",
        "web/style.css",
        "web/tests/x.ts",
        "web/src/app.tsx",
        "web/src/tag.jsx",
        "config.yml",
        "question.sql",
        "script.sh",
        "logic.lean",
    ] {
        fs::remove_file(dir.path().join(name)).unwrap();
    }
    tree.write("web/src/x.ts", SCRIPT);
    tree.write("pre_commit", concat!("#!", "/bin/sh\n# why\n"));
    tree.accepted("extensionless scripts are unread");

    let nogit = tempfile::tempdir().unwrap();
    let outside = Tree(nogit.path());
    outside.write("web/docs/placeholder.txt", "x\n");
    outside.write("web/src/x.ts", "// why\n");
    let (passed, stdout) = outside.run_in("web");
    assert!(
        !passed,
        "a subdirectory without readable git prefix is refused: {stdout}"
    );
    let excluded = tempfile::tempdir().unwrap();
    let only_excluded = Tree(excluded.path());
    only_excluded.write("docs/design/placeholder.txt", "x\n");
    only_excluded.write("web/src/repository.generated.ts", "// generated\n");
    only_excluded.write("vendor/overlord/web/src/A.svelte", "<!-- vendor -->\n");
    let (passed, stdout) = only_excluded.run();
    assert!(passed, "generated and vendor files without git: {stdout}");
}
