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
fn a_new_rust_comment_is_refused_in_every_form_and_against_every_base() {
    let dir = tempfile::tempdir().unwrap();
    let tree = tree(dir.path());
    let (passed, stdout) = tree.run();
    assert!(passed, "{stdout}");
    assert!(stdout.contains(
        "comments: rust 1 lines, rust-doc 1 lines, web 1 lines, lean 0 lines, lean-doc 0 lines, tla 0 lines, sql 0 lines, shell 0 lines, config 0 lines"
    ));

    tree.write("a.rs", &format!("{RUST}fn c() {{}} // again\n"));
    tree.refused("a.rs [comment.new] 1 rust comment lines that no changed file held before, the first being `// again`");
    tree.git(&["commit", "-am", "committed"]);
    tree.refused("the first being `// again`");
    tree.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    tree.refused("comment record unavailable");
    tree.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    tree.refused("the first being `// again`");
    tree.git(&["update-ref", "refs/remotes/origin/main", "base"]);

    tree.write("a.rs", "// other\nfn a() {}\n/// what\nfn b() {}\n");
    tree.refused("the first being `// other`");
    tree.write("a.rs", "/// why\nfn a() {}\n/// what\nfn b() {}\n");
    tree.refused("a.rs [comment.new] 1 rust-doc comment lines");
    for attribute in [
        "#[doc = \"why\"]",
        "# [doc = \"why\"]",
        "#! [doc = \"why\"]",
        "#[cfg_attr(all(), doc = \"why\")]",
        "#[allow(dead_code, reason = \"why\")]",
    ] {
        tree.write(
            "a.rs",
            &format!("fn a() {{}}\n/// what\n{attribute}\nfn b() {{}}\n"),
        );
        tree.refused("a.rs [comment.new] 1 rust-doc comment lines");
    }
    tree.write("a.rs", "fn a() {}\n/** what\n more */\nfn b() {}\n");
    tree.refused("a.rs [comment.new] 2 rust-doc comment lines");
    tree.write(
        "a.rs",
        &format!(
            "{RUST}#[allow(dead_code)]\n#[doc(hidden)]\n#[cases(&[1, 2], r#\"[\"#)]\nfn t() {{\n    log(1, reason = 2)\n}}\nfn ñ() -> (char, char, char, &'static str, &'static str) {{\n    ('\"', '\\'', 'é', \"// no\", r##\"\"# /* no */\"##)\n}}\n"
        ),
    );
    tree.accepted("attributes and comment markers inside literals");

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
fn a_new_web_or_specification_comment_is_refused_and_a_tool_directive_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let tree = tree(dir.path());
    tree.write(
        "web/src/x.ts",
        &format!(
            "{SCRIPT}/// <reference path=\"x\" />\n// @ts-expect-error\n// @ts-check\n// oxlint-disable-next-line no-console, no-alert\n// oxlint-disable-next-line no-console,no-alert\nexport const y: number = `//${{'//'}}//` + \"https://x\" + String(/[/]\\/\\//);\nexport const z = y++ / 2 + (y) / 2;\n"
        ),
    );
    tree.accepted("tool directives and comment markers inside literals");
    tree.write(
        "web/src/x.ts",
        &format!("{SCRIPT}/* @ts-ignore\n   and why */\nexport const y = 2;\n"),
    );
    tree.refused("web/src/x.ts [comment.new] 1 web comment lines that no changed file held before, the first being `and why */`");
    for (added, first) in [
        ("export const y = 2; /* two */", "/* two */"),
        ("export let y = 2; y = y++ / 2; // two", "// two"),
        (
            "// @ts-expect-error since it is wrong",
            "// @ts-expect-error since it is wrong",
        ),
        (
            "/* @recovery Nothing is kept. */",
            "/* @recovery Nothing is kept. */",
        ),
        ("// @ts-ignoreWhy", "// @ts-ignoreWhy"),
        (
            "// svelte-ignore a_rule and why",
            "// svelte-ignore a_rule and why",
        ),
        ("export const y = x! / 2; // two", "// two"),
        ("if (x) /\"/.test(x); // two", "// two"),
        ("while (x) /re/.test(x); // two", "// two"),
        ("for await (x of y) /\"/.test(x); // two", "// two"),
        ("yield /\"/.test(x); // two", "// two"),
        ("await /\"/.test(x); // two", "// two"),
        ("x instanceof /\"/; // two", "// two"),
        ("const o = {} / 2; // two", "// two"),
        ("if (x) {} /\"/.test(x); // two", "// two"),
        ("/// @ts-ignore", "/// @ts-ignore"),
        ("// / @ts-ignore", "// / @ts-ignore"),
        (
            "// svelte-ignore a11y_autofocus",
            "// svelte-ignore a11y_autofocus",
        ),
        (
            "/* svelte-ignore a11y_autofocus */",
            "/* svelte-ignore a11y_autofocus */",
        ),
        ("export const k = \"return\" / 2; // two", "// two"),
        ("const a = [.../\"/.exec(s)]; // two", "// two"),
        ("const a = `${\"yield\"}` / 2; // two", "// two"),
        ("const a = /return/ / 2; // two", "// two"),
        ("const f = function() {} / 2; // two", "// two"),
        ("const f = async function() {} / 2; // two", "// two"),
        ("const C = class {} / 2; // two", "// two"),
        ("const C = class extends Object {} / 2; // two", "// two"),
        ("const g = () => {} / 2; // two", "// two"),
        ("export default /\"/.test(\"x\"); // two", "// two"),
        ("{} /\"/.test(String(1)); // two", "// two"),
        ("label: {} /\"/.test(String(1)); // two", "// two"),
        ("function f() {}\n/\"/.test(\"x\"); // two", "// two"),
        ("class C {}\n/\"/.test(\"x\"); // two", "// two"),
        ("export function f() {}\n/\"/.test(\"x\"); // two", "// two"),
        ("export class C {}\n/\"/.test(\"x\"); // two", "// two"),
        ("async function f() {}\n/\"/.test(\"x\"); // two", "// two"),
        ("const z = foo.default / 2; // two", "// two"),
        ("const z = foo?.return / 2; // two", "// two"),
        ("const z = foo.delete / 2; // two", "// two"),
        ("const z = obj.if(x) / 2; // two", "// two"),
        ("const 값 = 1; const y = 값 / 2; // two", "// two"),
        (
            "export default function f() {}\n/\"/.test(\"x\"); // two",
            "// two",
        ),
        (
            "export default class C {}\n/\"/.test(\"x\"); // two",
            "// two",
        ),
        (
            "export default async function f() {}\n/\"/.test(\"x\"); // two",
            "// two",
        ),
        ("const a = 1;\n<!-- two", "<!-- two"),
        ("const a = 1;\n--> two", "--> two"),
        (
            "class C { #return = 1; m() { return this.#return / 2; } } // two",
            "// two",
        ),
        (
            "class C { #async = 1; m() { return this.#async / 2; } } // two",
            "// two",
        ),
        ("class C extends /\"/.constructor {} // two", "// two"),
        ("debugger\n/\"/.test(\"x\"); // two", "// two"),
        ("break\n/\"/.test(\"x\"); // two", "// two"),
        ("const of = 4; const y = of / 2; // two", "// two"),
        ("const async = 4; const y = async / 2; // two", "// two"),
        ("for (const x of /\"/.test(s)) {} // two", "// two"),
        (
            "const o = { function: 1 };\nfoo();\n{} /\"/.test(String(1)); // two\nexport {};",
            "// two",
        ),
        ("for (let of = 4; of / 2; ) {} // two", "// two"),
        ("let await = 4; const y = await / 2; // two", "// two"),
        ("let yield = 4; const y = yield / 2; // two", "// two"),
    ] {
        tree.write("web/src/x.ts", &format!("{SCRIPT}{added}\n"));
        tree.refused(&format!("the first being `{first}`"));
    }
    tree.write(
        "web/src/x.ts",
        &format!("{SCRIPT}const a = 1 /* return */ / 2; // two\n"),
    );
    tree.refused("web/src/x.ts [comment.new] 2 web comment lines that no changed file held before, the first being `/* return */`");
    tree.write(
        "nest.sql",
        "/* outer /* inner */ don't */ -- why\nSELECT 1;\n",
    );
    tree.refused("nest.sql [comment.new] 2 sql comment lines that no changed file held before");
    fs::remove_file(dir.path().join("nest.sql")).unwrap();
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
        &format!(
            "{PAGE}<!-- svelte-ignore a11y_autofocus a11y_no_static_element_interactions -->\n<a href=\"https://x\">x</a>\n"
        ),
    );
    tree.accepted("a svelte directive and a link");
    for added in [
        "<!-- why -->\n",
        "<script module>\n  // why\n</script>\n",
        "<style>\n  /* why */\n</style>\n",
        "<style>\n  /* @ts-ignore */\n</style>\n",
        "<b onclick={() => {\n  x++; // why\n}}>{#if x}{x}{/if}</b>\n",
        "<b>{#if x}{x}{/if}{x /* why */}</b>\n",
        "<scripture/>\n<!-- why -->\n",
        "<styleish/>\n<!-- why -->\n",
        "<p title=\"<script>\">x</p>\n<!-- why -->\n",
        "<p title=\"<style>\">x</p>\n<!-- why -->\n",
        "<script data-x=\">\">\n  let x = 1;\n</script>\n<!-- why -->\n",
        "<b title={x /* why */}>x</b>\n",
        "<b title={x > 0 ? x : 0 /* why */}>x</b>\n",
        "<b title=\"{x /* why */}\">x</b>\n",
        "<SCRIPT>\n// why\n</SCRIPT>\n",
        "<STYLE>\n/* why */\n</STYLE>\n",
        "<script>\n  // svelte-ignore a11y_autofocus\n</script>\n",
        "<div style=\"/* why */ color: red\">x</div>\n",
        "<button onclick=\"go(); // why\">x</button>\n",
        "<div style=color:red/* why */>x</div>\n",
        "<button onclick=go();//why>x</button>\n",
        "<script lang=\"ts\">\n  let x = 1;\n  <!-- svelte-ignore a11y_autofocus this-explains-why -->\n</script>\n",
        "<!-- @ts-ignore -->\n",
    ] {
        tree.write("web/src/P.svelte", &format!("{PAGE}{added}"));
        tree.refused("web/src/P.svelte [comment.new] 1 web comment lines");
    }
    tree.write("web/src/P.svelte", PAGE);
    for (name, text, kind) in [
        (
            "web/src/t.css",
            "a { content: \"/* no */\"; } /* why */\n",
            "web",
        ),
        (
            "web/src/d.css",
            "a { color: red; } /* @ts-ignore */\n",
            "web",
        ),
        ("web/static/s.js", "const s = '//'; // why\n", "web"),
        ("web/src/new.cjs", "// why\n", "web"),
        ("new.sql", "-- why\nSELECT 1;\n", "sql"),
        ("block.sql", "/* why */\nSELECT 1;\n", "sql"),
        ("quote.sql", "SELECT 'a\\' -- why\n;", "sql"),
        ("escape.sql", "SELECT E'it\\'s'; -- why\n", "sql"),
        ("new.sh", "# why\necho hi\n", "shell"),
        ("quote.sh", "echo 'a\\' # why\necho ok\n", "shell"),
        ("ansi.sh", "printf \"%s\\n\" $'it\\'s' # why\n", "shell"),
        ("subst.sh", "x=\"$(echo hi\n# why\n)\"\n", "shell"),
        ("arith-comment.sh", "x=$((1 + 2 # why\n))\n", "shell"),
        (
            "arith-subst.sh",
            "x=$(( $(echo 1 # why\n) + 2 ))\n",
            "shell",
        ),
        ("backtick.sh", "x=`# why`\n", "shell"),
        ("embback.sh", "x=\"`# why\n`\"\n", "shell"),
        (
            "heredoc-ansi.sh",
            "cat <<$'EOF'\ndata\nEOF\n# why\n",
            "shell",
        ),
        (".githooks/pre-commit", "# why\n", "shell"),
        ("arith.sh", "n=$((1 << 2))\n# why\necho done\n", "shell"),
        ("arith2.sh", "((1 << 2))\n# why\necho done\n", "shell"),
        ("S2.cfg", "INIT Init\n\\* violates why\n", "tla"),
        ("I.lean", "def s := s!\"{x -- why\n}\"\n", "lean"),
        ("new.yml", "# why\nkey: value\n", "config"),
        ("multi.yml", "key: \"a\nb\" # why\n", "config"),
        ("head.yml", "key: | # why\n  # body\n", "config"),
        ("apostrophe.yml", "key: don't panic\n# why\n", "config"),
        ("plainquote.yml", "key: say \"hi\n# why\n", "config"),
        (
            "dedent.yml",
            "key: |\n    text\n  # why\nother: 1\n",
            "config",
        ),
        ("new.toml", "# why\nkey = 1\n", "config"),
        ("inline.toml", "key = 1# why\n", "config"),
        ("section.toml", "[a]# why\n", "config"),
        ("multi.toml", "x = \"\"\"\na\n\"\"\" # why\n", "config"),
        ("S.lean", "def s := \"-- no\" -- why\n", "lean"),
        ("S.lean", "/-- why -/\ndef s := '\"'\n", "lean-doc"),
        ("S.tla", "s == \"\\\\* no\" \\* why\n", "tla"),
        ("S.lean", "def s : Char := '\\\"' -- why\n", "lean"),
        ("S.lean", "def s := r#\"a\"b\"# -- why\n", "lean"),
        ("S.tla", "(* why *)\ns == 1\n", "tla"),
        ("S.tla", "\\* violates Safe\n", "tla"),
        ("S.cfg", "\\* violates Safe\n\\* why\nINIT Init\n", "tla"),
        ("web/src/app.html", "<!-- why -->\n<p>x</p>\n", "web"),
        (
            "web/src/app.html",
            "<div style=\"/* why */ color: red\">x</div>\n",
            "web",
        ),
        (
            "web/src/app.html",
            "<button onclick=\"go(); // why\">x</button>\n",
            "web",
        ),
        (
            "web/src/app.html",
            "<div style=color:red/* why */>x</div>\n",
            "web",
        ),
        (
            "web/src/app.html",
            "<button onclick=go();//why>x</button>\n",
            "web",
        ),
    ] {
        tree.write(name, text);
        tree.refused(&format!("{name} [comment.new] 1 {kind} comment lines"));
        fs::remove_file(dir.path().join(name)).unwrap();
    }
    tree.write("ok.sh", concat!("#", "!", "/bin/sh\necho hi\n"));
    tree.write("ok.sql", "SELECT '-- no', '/* no */', 'it''s -- no';\n");
    tree.write(
        "heredoc.sh",
        "cat <<'EOF'\n# literal data\nEOF\necho done\n",
    );
    tree.write(
        "web/src/literal.html",
        "<div data-x=\"{ foo /* literal */ }\">x</div>\n<script>\n// @vite-ignore\nconst x = import(\"x\");\n</script>\n",
    );
    tree.write("web/src/unread.tsx", "// not read\n");
    tree.write(
        "dollar.sql",
        "CREATE FUNCTION f() RETURNS int LANGUAGE sql AS $$\n-- why\nSELECT 1;\n$$;\n",
    );
    tree.write("block.yml", "key: |\n  # text\nvalue: 1\n");
    tree.write("quoted.toml", "key = \"# no\"\n");
    tree.accepted(
        "a shell interpreter line, heredoc data, HTML braces, SQL literals, config strings and unread JSX",
    );
    fs::remove_file(dir.path().join("ok.sh")).unwrap();
    fs::remove_file(dir.path().join("ok.sql")).unwrap();
    fs::remove_file(dir.path().join("heredoc.sh")).unwrap();
    fs::remove_file(dir.path().join("dollar.sql")).unwrap();
    fs::remove_file(dir.path().join("block.yml")).unwrap();
    fs::remove_file(dir.path().join("quoted.toml")).unwrap();
    fs::remove_file(dir.path().join("web/src/literal.html")).unwrap();
    fs::remove_file(dir.path().join("web/src/unread.tsx")).unwrap();
    tree.write("S.lean", "def s := \"-- no /- no -/\"\n");
    tree.write("S.tla", "s == \"(* no *)\"\n");
    tree.accepted("comment markers inside specification strings");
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
