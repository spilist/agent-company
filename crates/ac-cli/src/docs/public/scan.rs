use crate::storage::digest;
use regex::bytes::Regex;
use std::collections::HashMap;

const MACHINES: [&str; 5] = [
    "ad0d5e9ea49c64d351dab8126a7e55afc01db831017713a7b3f522cdd46a6431",
    "5f751e08c9cb40a3e239a4d4b7762296d3b238b71285276adb7ca0376297ef5c",
    "6bc0f9c4ecb0acbebf1b9f6c816bdd66f4885f67c917d9e141cf893014fba936",
    "9db0d7a507a37ba86c43b9ee708998bccb4b2470c9300a1eceed706803c9af75",
    "e53072b306cece212992c8ace4ea90a9f9a5a14df26900ca5ae195e5abef98bd",
];

#[derive(Clone)]
pub(super) struct Scanner {
    patterns: [(&'static str, Regex); 3],
    version: Regex,
    label: Regex,
    known: HashMap<Vec<u8>, bool>,
}

impl Scanner {
    pub(super) fn new() -> super::Result<Self> {
        let settings = std::env::var_os("AC_SETTINGS")
            .map(std::fs::read_to_string)
            .transpose()
            .map_err(|_| "cannot read AC_SETTINGS for public check")?;
        Ok(Self::from_settings(settings.as_deref().unwrap_or_default()))
    }

    pub(super) fn from_settings(settings: &str) -> Self {
        let mut known = HashMap::new();
        for (key, value) in settings.lines().filter_map(|line| line.split_once('=')) {
            if matches!(key.trim(), "MACHINE" | "MAIN") {
                known.insert(
                    value
                        .trim()
                        .trim_matches(['"', '\''])
                        .to_ascii_lowercase()
                        .into_bytes(),
                    true,
                );
            }
        }
        Self {
            patterns: [
                (
                    "email",
                    r"(?i-u)[a-z0-9.!#$%&'*+/=?^_`{|}~-]+@[a-z0-9_-]+(?:\.[a-z0-9_-]+)*\.[a-z]{2,}",
                ),
                ("home", r"(?i)[/\\](?:home|users)[/\\]+[\p{L}\p{N}_.-]"),
                ("tailnet", r"(?i-u)[a-z0-9-]+\.ts\.net\b"),
            ]
            .map(|(name, re)| (name, Regex::new(re).unwrap())),
            version: Regex::new(r"^[0-9]+\.[0-9]+\.[0-9]+-").unwrap(),
            label: Regex::new(r"(?i-u)[a-z0-9]+(?:-[a-z0-9]+)*").unwrap(),
            known,
        }
    }

    fn names_private(&self, re: &Regex, line: &[u8]) -> bool {
        let mut from = 0;
        while let Some(found) = re.find_at(line, from) {
            match found.as_bytes().iter().position(|b| *b == b'@') {
                Some(at) if self.version.is_match(&line[found.start() + at + 1..]) => {
                    from = found.start() + at + 1;
                }
                _ => return true,
            }
        }
        false
    }

    fn machine(known: &mut HashMap<Vec<u8>, bool>, token: &[u8]) -> bool {
        let token = token.to_ascii_lowercase();
        if let Some(found) = known.get(&token) {
            return *found;
        }
        if !matches!(token.len(), 2 | 4 | 6 | 14) {
            return false;
        }
        let found = MACHINES.contains(&digest(&token).as_str());
        known.insert(token, found);
        found
    }

    pub(super) fn batch(&mut self, files: &[&[u8]]) -> Vec<super::Hits> {
        let workers = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(16);
        if workers == 1 || files.len() < 16 {
            return files.iter().map(|file| self.inspect(file)).collect();
        }
        let mut results = vec![super::Hits::new(); files.len()];
        let pending = std::sync::Mutex::new(files.iter().zip(&mut results));
        std::thread::scope(|scope| {
            for _ in 0..workers {
                let mut scanner = self.clone();
                let pending = &pending;
                scope.spawn(move || {
                    loop {
                        let Some((file, hits)) = pending.lock().unwrap().next() else {
                            break;
                        };
                        *hits = scanner.inspect(file);
                    }
                });
            }
        });
        results
    }

    pub(super) fn inspect(&mut self, bytes: &[u8]) -> Vec<(usize, &'static str, String)> {
        let mut hits = Vec::new();
        if bytes.contains(&0) && std::str::from_utf8(bytes).is_err() {
            return hits;
        }
        for (i, line) in bytes.split(|b| *b == b'\n').enumerate() {
            for (kind, re) in &self.patterns {
                if self.names_private(re, line) {
                    hits.push((i + 1, *kind, digest(line)));
                }
            }

            if self.label.find_iter(line).any(|m| {
                Self::machine(&mut self.known, m.as_bytes())
                    || (m.as_bytes().contains(&b'-')
                        && m.as_bytes()
                            .split(|b| *b == b'-')
                            .any(|part| Self::machine(&mut self.known, part)))
            }) {
                hits.push((i + 1, "machine", digest(line)));
            }
        }
        hits
    }
}

pub(super) fn manuscript(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.starts_with("docs/wiki/")
        || lower.starts_with("wiki/")
        || lower.starts_with(".worker/")
        || matches!(
            lower.rsplit('/').next(),
            Some("commander remarks.md" | "company architecture.md")
        )
}
