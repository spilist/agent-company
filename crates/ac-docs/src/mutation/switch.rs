use super::{Result, atomic, items::Item, output};
use ra_ap_rustc_lexer::{FrontmatterAllowed, TokenKind, tokenize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    ops::Range,
    path::{Path, PathBuf},
    process::Command,
};

const SWITCH: &str = r#"
#[cfg(test)]
mod mutant_switch {
    use std::{io::Write, sync::{OnceLock, atomic::{AtomicBool, Ordering}}};
    static CHOSEN: OnceLock<Option<usize>> = OnceLock::new();
    static TOLD: AtomicBool = AtomicBool::new(false);
    pub fn on(id: usize) -> bool {
        let chosen = CHOSEN.get_or_init(|| std::env::var("AC_MUTANT").ok().map(|id| id.parse().unwrap()));
        if *chosen != Some(id) {
            return false;
        }
        if !TOLD.swap(true, Ordering::Relaxed) {
            writeln!(std::io::stderr(), "mutant {id} is active").unwrap();
        }
        true
    }
}
"#;

pub(super) struct Switched {
    pub text: String,
    spans: Vec<(Range<usize>, usize)>,
}

impl Switched {
    pub fn new(text: &str, items: &[(usize, &Item)]) -> Self {
        let mut bodies = BTreeMap::<usize, Vec<_>>::new();
        let mut edits = Vec::new();
        for &(id, item) in items {
            let on = format!("if mutant_switch::on({id})");
            if item.kind == "dispatch" {
                let original = &text[item.start..item.end];
                let arm = format!("{on} {{ {} }} else {{ {original} }}", item.mutated);
                edits.push((item.start..item.end, vec![(Some(id), arm)]));
            } else {
                let body = format!("{on} {{ return {} }}\n", item.mutated);
                bodies.entry(item.start).or_default().push((Some(id), body));
            }
        }
        for (start, mut pieces) in bodies {
            pieces.insert(0, (None, "\n#[cfg(test)]\n{\n".into()));
            pieces.push((None, "}\n".into()));
            edits.push((start + 1..start + 1, pieces));
        }
        edits.sort_by_key(|(range, _)| range.start);
        let (mut done, mut at, mut spans) = (String::new(), 0, Vec::new());
        for (range, pieces) in edits {
            done.push_str(&text[at..range.start]);
            at = range.end;
            for (id, piece) in pieces {
                let start = done.len();
                done.push_str(&piece);
                spans.extend(id.map(|id| (start..done.len(), id)));
            }
        }
        done.push_str(&text[at..]);
        done.push_str(SWITCH);
        Self { text: done, spans }
    }

    fn holder(&self, at: usize) -> Option<usize> {
        let holds = |(span, _): &&(Range<usize>, usize)| span.contains(&at);
        self.spans.iter().find(holds).map(|(_, id)| *id)
    }
}

pub(super) fn released(text: &str) -> Vec<&str> {
    let mut at = 0;
    let tokens = tokenize(text, FrontmatterAllowed::No).filter_map(|token| {
        let start = at;
        at += token.len as usize;
        (token.kind != TokenKind::Whitespace).then(|| &text[start..at])
    });
    let tokens: Vec<_> = tokens.collect();
    let (mut kept, mut next) = (Vec::new(), 0);
    while next < tokens.len() {
        if !tokens[next..].starts_with(&["#", "[", "cfg", "(", "test", ")", "]"]) {
            kept.push(tokens[next]);
            next += 1;
            continue;
        }
        next += 7;
        let mut depth = 0;
        while next < tokens.len() {
            let token = tokens[next];
            next += 1;
            match token {
                "{" | "(" | "[" => depth += 1,
                "}" | ")" | "]" => depth -= 1,
                _ => (),
            }
            if depth == 0 && matches!(token, "}" | ";") {
                break;
            }
        }
    }
    kept
}

pub(super) struct Originals(Vec<(PathBuf, String)>);

impl Drop for Originals {
    fn drop(&mut self) {
        for (path, text) in &self.0 {
            if let Err(error) = atomic(path, text.as_bytes()) {
                eprintln!("{} still holds the mutants: {error}", path.display());
            }
        }
    }
}

pub(super) struct Built {
    pub tests: BTreeMap<String, (PathBuf, PathBuf)>,
    pub invalid: BTreeMap<usize, String>,
    pub _originals: Option<Originals>,
}

fn invalid(line: &Value, files: &BTreeMap<PathBuf, Switched>) -> Vec<(usize, String)> {
    if line["message"]["level"] != "error" {
        return Vec::new();
    }
    let spans = line["message"]["spans"].as_array().into_iter().flatten();
    let blamed = |span: &Value| {
        let path = fs::canonicalize(span["file_name"].as_str()?).ok()?;
        let at = span["byte_start"].as_u64()? as usize;
        let id = files.get(&path)?.holder(at)?;
        let said = line["message"]["message"].as_str();
        Some((id, said.unwrap_or("it does not compile").to_owned()))
    };
    spans
        .filter(|span| span["is_primary"] == true)
        .filter_map(blamed)
        .collect()
}

pub(super) fn build(items: &[Item]) -> Result<Built> {
    let mut originals = Originals(Vec::new());
    let names: BTreeSet<_> = items.iter().map(|item| item.rule.file.as_str()).collect();
    for name in names {
        let path = fs::canonicalize(name)?;
        let text = fs::read_to_string(&path)?;
        originals.0.push((path, text));
    }
    let mut refused = BTreeMap::new();
    loop {
        let mut files = BTreeMap::new();
        for (path, text) in &originals.0 {
            let mut own = Vec::new();
            for (id, item) in items.iter().enumerate() {
                if item.kind != "span-error"
                    && !refused.contains_key(&id)
                    && fs::canonicalize(&item.rule.file)? == *path
                {
                    own.push((id, item));
                }
            }
            let switched = Switched::new(text, &own);
            if released(&switched.text) != released(text) {
                return Err(format!("{}: a mutant is outside test code", path.display()).into());
            }
            atomic(path, switched.text.as_bytes())?;
            files.insert(path.clone(), switched);
        }
        let done = Command::new("cargo")
            .args([
                "test",
                "--locked",
                "--lib",
                "--no-run",
                "--message-format=json",
            ])
            .output()?;
        let text = String::from_utf8(done.stdout)?;
        let lines = text.lines().map(serde_json::from_str);
        let lines: Vec<Value> = lines.collect::<std::result::Result<_, _>>()?;
        if done.status.success() {
            let mut tests = BTreeMap::new();
            for line in lines.iter().filter(|line| line["profile"]["test"] == true) {
                let (Some(manifest), Some(binary)) =
                    (line["manifest_path"].as_str(), line["executable"].as_str())
                else {
                    continue;
                };
                let dir = Path::new(manifest).with_file_name("");
                let list = String::from_utf8(output(Command::new(binary).arg("--list"))?)?;
                for test in list.lines().filter_map(|line| line.strip_suffix(": test")) {
                    tests.insert(test.to_owned(), (dir.clone(), binary.into()));
                }
            }
            return Ok(Built {
                tests,
                invalid: refused,
                _originals: Some(originals),
            });
        }
        let before = refused.len();
        for (id, said) in lines.iter().flat_map(|line| invalid(line, &files)) {
            refused.entry(id).or_insert(said);
        }
        if refused.len() == before {
            for line in &lines {
                eprint!("{}", line["message"]["rendered"].as_str().unwrap_or(""));
            }
            let said = String::from_utf8_lossy(&done.stderr);
            return Err(format!("the mutants did not compile: {said}").into());
        }
    }
}
