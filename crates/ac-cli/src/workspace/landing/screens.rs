use super::{Result, generated};
use crate::storage::digest;
use serde_json::{Value, json};
use std::{fs, io::Cursor, path::Path};

mod capture;
pub use capture::capture;
pub(super) use capture::prepare;

const PAGES: [&str; 6] = [
    "level0",
    "repository",
    "goal-board",
    "postit",
    "files",
    "links",
];
const SIZES: [(&str, usize, usize); 2] = [("390x844-touch", 390, 844), ("1280x800", 1280, 800)];

pub(super) struct Pair<'a> {
    pub base: &'a str,
    pub head: &'a str,
    pub merge: &'a str,
    pub tree: &'a str,
}

fn pixels(bytes: &[u8], width: usize, height: usize) -> Result<Vec<u8>> {
    let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info()?;
    let info = reader.info();
    if info.width as usize != width
        || info.height as usize != height
        || info.animation_control.is_some()
        || info.bit_depth != png::BitDepth::Eight
        || info.color_type != png::ColorType::Rgb
        || info.trns.is_some()
    {
        return Err(format!("Expected a {width}x{height} opaque RGB browser capture").into());
    }
    let mut bytes = vec![0; width * height * 3];
    reader.next_frame(&mut bytes)?;
    reader.finish()?;
    Ok(bytes)
}

fn encode(data: &[u8], width: usize, height: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(data)?;
    writer.finish()?;
    Ok(bytes)
}

struct Column {
    width: usize,
    data: Vec<u8>,
}

fn compare(before: &[u8], after: &[u8], width: usize) -> (usize, Option<Column>) {
    if before == after {
        return (0, None);
    }
    let mut count = 0;
    let height = before.len() / 3 / width;
    let mut mark = vec![245; before.len()];
    for (index, (a, b)) in before
        .as_chunks::<3>()
        .0
        .iter()
        .zip(after.as_chunks::<3>().0)
        .enumerate()
    {
        if a == b {
            continue;
        }
        count += 1;
        let (x, y) = (index % width, index / width);
        for row in y.saturating_sub(3)..=(y + 3).min(height - 1) {
            let start = (row * width + x.saturating_sub(3)) * 3;
            let end = (row * width + (x + 4).min(width)) * 3;
            mark[start..end].as_chunks_mut::<3>().0.fill([212, 0, 72]);
        }
    }
    (
        count,
        Some(Column {
            width,
            data: [before, after, &mark].concat(),
        }),
    )
}

fn sheet(columns: &[Column]) -> Result<Vec<u8>> {
    let width = columns.iter().map(|c| c.width).sum::<usize>();
    let height = columns
        .iter()
        .map(|c| c.data.len() / 3 / c.width)
        .max()
        .ok_or("Empty difference")?;
    let mut data = vec![255; width * height * 3];
    let mut x = 0;
    for col in columns {
        for (row, source) in col.data.chunks_exact(3 * col.width).enumerate() {
            let start = (row * width + x) * 3;
            data[start..start + source.len()].copy_from_slice(source);
        }
        x += col.width;
    }
    encode(&data, width, height)
}

fn rule_report(dir: &Path, side: &str) -> Result<Value> {
    let path = dir.join(side).join("rules.json");
    if path.try_exists()? {
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    } else {
        Ok(Value::Null)
    }
}

fn failed_rules(report: &Value) -> Vec<String> {
    let mut failed = Vec::new();
    for screen in report["screens"].as_array().into_iter().flatten() {
        let name = screen["screen"].as_str().unwrap_or_default();
        let size = screen["size"].as_str().unwrap_or_default();
        for rule in screen["rules"].as_array().into_iter().flatten() {
            if rule["pass"].as_bool() == Some(false) {
                failed.push(format!(
                    "{name} {size}: {} ({})",
                    rule["rule"].as_str().unwrap_or_default(),
                    rule["actual"].as_str().unwrap_or_default()
                ));
            }
        }
    }
    failed
}

fn measure(dir: &Path, pair: &Pair, write: bool) -> Result<Value> {
    let rules = json!({"before":rule_report(dir, "before")?,"after":rule_report(dir, "after")?});
    if rules["after"].is_null() {
        return Err("The candidate screen rule report is missing".into());
    }
    let failed = failed_rules(&rules["after"]);
    if !failed.is_empty() {
        return Err(format!("Screen rules failed: {}", failed.join("; ")).into());
    }
    let mut photos = Vec::new();
    let mut images = Vec::new();
    for page in PAGES {
        let mut columns = Vec::new();
        for (size, width, height) in SIZES {
            let name = format!("{page}-{size}.png");
            let before = fs::read(dir.join("before").join(&name))?;
            let after = fs::read(dir.join("after").join(&name))?;
            let (count, column) = compare(
                &pixels(&before, width, height)?,
                &pixels(&after, width, height)?,
                width,
            );
            photos.push(json!({"file": name, "before":digest(&before), "after":digest(&after),"changed_pixels":count}));
            columns.extend(column);
        }
        if !columns.is_empty() {
            let data = sheet(&columns)?;
            let name = format!("difference-{page}.png");
            if write {
                fs::write(dir.join(&name), &data)?;
            } else if fs::read(dir.join(&name))? != data {
                return Err(format!("Difference image changed: {name}").into());
            }
            images.push(json!({"file":name,"id":digest(&data)}));
        }
    }
    let outcome = if images.is_empty() {
        "no visible change"
    } else {
        "visible change"
    };
    Ok(
        json!({"base":pair.base,"head":pair.head,"merge":pair.merge,"tree":pair.tree,
       "outcome":outcome,"photos":photos,"images":images,"rules":rules}),
    )
}

fn record(dir: &Path, pair: &Pair) -> Result<Value> {
    let evidence = measure(dir, pair, true)?;
    fs::write(
        dir.join("screens.json"),
        serde_json::to_vec_pretty(&evidence)?,
    )?;
    Ok(evidence)
}

pub(super) fn missing(git: &Path, pair: &Pair, web: bool) -> Result<bool> {
    Ok(!generated::screens_ready(web, None)
        && !git.join("ac-screens").join(pair.merge).try_exists()?)
}

pub(super) fn read(git: &Path, pair: &Pair, web: bool) -> Result<Value> {
    let dir = git.join("ac-screens").join(pair.merge);
    let evidence = if dir.try_exists()? {
        let saved: Value = serde_json::from_slice(&fs::read(dir.join("screens.json"))?)?;
        let actual = measure(&dir, pair, false)?;
        if actual != saved {
            return Err(
                "Screen evidence no longer matches the tested integration and photographs".into(),
            );
        }
        actual
    } else {
        Value::Null
    };
    if !generated::screens_ready(web, changed(&evidence)) {
        return Err(format!(
            "Before asking for approval, run ac worker screens {} on the trusted Verify merge",
            pair.merge
        )
        .into());
    }
    Ok(evidence)
}

pub(super) fn changed(evidence: &Value) -> Option<bool> {
    evidence["images"]
        .as_array()
        .map(|images| !images.is_empty())
}

pub(super) fn illustrated(evidence: &Value, question: &Value) -> bool {
    let attached = evidence["images"].as_array().is_some_and(|expected| {
        question["images"]
            .as_array()
            .is_some_and(|ids| expected.iter().all(|image| ids.contains(&image["id"])))
    });
    generated::illustrated(changed(evidence), attached)
}

#[cfg(test)]
pub(super) fn fixture(dir: &Path, pair: &Pair, change: bool) -> Result<Value> {
    let out = dir.join("ac-screens").join(pair.merge);
    for side in ["before", "after"] {
        fs::create_dir_all(out.join(side))?;
        fs::write(
            out.join(side).join("rules.json"),
            serde_json::to_vec(&json!({"origin":"fixture","screens":[]}))?,
        )?;
        fs::write(out.join(side).join("rules.md"), "# Look rules\n\n")?;
    }
    for (size, width, height) in SIZES {
        let mut pixels = vec![255; width * height * 3];
        let before = encode(&pixels, width, height)?;
        pixels[0] -= 1;
        let after = encode(&pixels, width, height)?;
        for page in PAGES {
            let file = format!("{page}-{size}.png");
            fs::write(out.join("before").join(&file), &before)?;
            fs::write(
                out.join("after").join(file),
                if change && page == "postit" {
                    &after
                } else {
                    &before
                },
            )?;
        }
    }
    record(&out, pair)
}

#[cfg(test)]
#[test]
fn a_broken_base_allows_a_repair_but_a_broken_candidate_cannot_be_recorded_or_reused() {
    let dir = tempfile::tempdir().unwrap();
    let (base, head, merge, tree) = (
        "a".repeat(40),
        "b".repeat(40),
        "c".repeat(40),
        "d".repeat(40),
    );
    let pair = Pair {
        base: &base,
        head: &head,
        merge: &merge,
        tree: &tree,
    };
    let evidence = fixture(dir.path(), &pair, false).unwrap();
    let out = dir.path().join("ac-screens").join(pair.merge);
    let measurements = dir.path().join("measurements.json");
    fs::write(&measurements, r#"[{"screen":"level0","size":"390x844-touch","file":"level0-390x844-touch.png","overflow":3,"chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]}]"#).unwrap();
    let report = out.join("screens.json");
    fs::remove_file(&report).unwrap();
    crate::workspace::look::rules::report("fixture", &out.join("before"), &measurements).unwrap();
    let failed: Value =
        serde_json::from_slice(&fs::read(out.join("before/rules.json")).unwrap()).unwrap();
    assert_eq!(record(&out, &pair).unwrap()["rules"]["before"], failed);

    fs::remove_file(&report).unwrap();
    fs::write(
        out.join("before/rules.json"),
        serde_json::to_vec(&evidence["rules"]["before"]).unwrap(),
    )
    .unwrap();
    crate::workspace::look::rules::report("fixture", &out.join("after"), &measurements).unwrap();
    let failed: Value =
        serde_json::from_slice(&fs::read(out.join("after/rules.json")).unwrap()).unwrap();
    let error = record(&out, &pair).unwrap_err().to_string();
    assert!(error.contains("no-horizontal-overflow"), "{error}");
    assert!(!report.exists());
    let mut saved = evidence;
    saved["rules"]["after"] = failed;
    fs::write(
        out.join("screens.json"),
        serde_json::to_vec_pretty(&saved).unwrap(),
    )
    .unwrap();
    let error = read(dir.path(), &pair, false).unwrap_err().to_string();
    assert!(error.contains("no-horizontal-overflow"), "{error}");
}
