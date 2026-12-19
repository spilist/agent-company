use super::{Result, generated};
use crate::{
    storage::digest,
    workspace::look::rules::{self, SCREEN_PAGES, SCREEN_SIZES},
};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, io::Cursor, path::Path};

mod capture;
pub use capture::capture;
pub(super) use capture::prepare;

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

fn measure(dir: &Path, pair: &Pair, write: bool) -> Result<Value> {
    let mut photos = Vec::new();
    let mut images = Vec::new();
    for page in SCREEN_PAGES {
        let mut columns = Vec::new();
        for (size, width, height) in SCREEN_SIZES {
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
       "outcome":outcome,"photos":photos,"images":images}),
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

pub(super) fn validate_side(dir: &Path) -> Result<()> {
    for page in SCREEN_PAGES {
        for (size, width, height) in SCREEN_SIZES {
            let name = format!("{page}-{size}.png");
            let bytes = fs::read(dir.join(&name))
                .map_err(|error| format!("Missing captured photograph {name}: {error}"))?;
            pixels(&bytes, width, height)
                .map_err(|error| format!("Invalid captured photograph {name}: {error}"))?;
        }
    }
    Ok(())
}

pub(super) fn bind_side(dir: &Path, pair: &Pair, side: &str) -> Result<()> {
    let mut files = Vec::new();
    for page in SCREEN_PAGES {
        for (size, _, _) in SCREEN_SIZES {
            let name = format!("{page}-{size}.png");
            let bytes = fs::read(dir.join(&name))?;
            files.push(json!({"file":name,"digest":digest(&bytes)}));
        }
    }
    fs::write(
        dir.join("binding.json"),
        serde_json::to_vec_pretty(&json!({
            "base":pair.base,
            "head":pair.head,
            "merge":pair.merge,
            "tree":pair.tree,
            "side":side,
            "photos":files,
        }))?,
    )?;
    Ok(())
}

fn validate_binding(dir: &Path, pair: &Pair, side: &str) -> Result<()> {
    let binding: Value = serde_json::from_slice(&fs::read(dir.join("binding.json"))?)?;
    let photos = binding["photos"]
        .as_array()
        .ok_or("Retained screen side has no photograph binding")?;
    let expected = SCREEN_PAGES
        .iter()
        .flat_map(|page| {
            SCREEN_SIZES
                .iter()
                .map(move |(size, _, _)| format!("{page}-{size}.png"))
        })
        .collect::<BTreeSet<_>>();
    let actual = photos
        .iter()
        .map(|photo| photo["file"].as_str().unwrap_or("").to_owned())
        .collect::<BTreeSet<_>>();
    let bound = binding["base"] == pair.base
        && binding["head"] == pair.head
        && binding["merge"] == pair.merge
        && binding["tree"] == pair.tree
        && binding["side"] == side
        && photos.len() == expected.len()
        && actual == expected;
    let valid = bound
        && photos.iter().all(|photo| {
            photo["file"]
                .as_str()
                .and_then(|name| fs::read(dir.join(name)).ok())
                .is_some_and(|bytes| photo["digest"] == digest(&bytes))
        });
    if !valid {
        return Err(
            "Retained screen side no longer matches its integration and photographs".into(),
        );
    }
    Ok(())
}

fn validate_retained_before(dir: &Path, pair: &Pair) -> Result<()> {
    let before = dir.join("before");
    if !before.try_exists()? {
        return Ok(());
    }
    if !before.is_dir() {
        return Err("Retained before screen side is not a directory".into());
    }
    validate_side(&before)?;
    validate_binding(&before, pair, "before")?;
    let report: Value = serde_json::from_slice(
        &fs::read(before.join("rules.json"))
            .map_err(|error| format!("Retained before rule report is unreadable: {error}"))?,
    )?;
    let screens = report["screens"]
        .as_array()
        .ok_or("Retained before rule report has no screens")?;
    let actual = screens
        .iter()
        .map(|screen| {
            (
                screen["screen"].as_str().unwrap_or("").to_owned(),
                screen["size"].as_str().unwrap_or("").to_owned(),
                screen["file"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect::<BTreeSet<_>>();
    let expected = SCREEN_PAGES
        .iter()
        .flat_map(|page| {
            SCREEN_SIZES.iter().map(move |(size, _, _)| {
                (
                    (*page).to_owned(),
                    (*size).to_owned(),
                    format!("{page}-{size}.png"),
                )
            })
        })
        .collect::<BTreeSet<_>>();
    let markdown = fs::read_to_string(before.join("rules.md"))?;
    let rules_valid = screens.len() == expected.len()
        && actual == expected
        && report["origin"]
            .as_str()
            .is_some_and(|origin| !origin.is_empty())
        && rules::retained_report_valid(screens, &markdown);
    if !rules_valid {
        return Err("Retained before rule report does not match its photographs".into());
    }
    Ok(())
}

fn validate_unavailable_files(dir: &Path, pair: &Pair) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        match name.to_str() {
            Some("screens.json") => (),
            Some("before.required") => {
                let binding: Value =
                    serde_json::from_slice(&fs::read(dir.join("before.required"))?)?;
                if !bound(&binding, pair) || binding["side"] != "before" {
                    return Err("Retained before marker does not match the integration".into());
                }
                if !dir.join("before").is_dir() {
                    return Err("Retained before photographs are missing".into());
                }
            }
            Some("before") => validate_retained_before(dir, pair)?,
            _ => {
                return Err(format!(
                    "Unavailable screen record includes unrelated evidence: {}",
                    name.to_string_lossy()
                )
                .into());
            }
        }
    }
    Ok(())
}

pub(super) fn require_before(dir: &Path, pair: &Pair) -> Result<()> {
    let binding = json!({
        "base":pair.base,"head":pair.head,"merge":pair.merge,"tree":pair.tree,"side":"before",
    });
    fs::write(
        dir.join("before.required"),
        serde_json::to_vec_pretty(&binding)?,
    )?;
    Ok(())
}

pub(super) fn missing(git: &Path, pair: &Pair, web: bool) -> Result<bool> {
    Ok(!generated::screens_ready(web, false)
        && !git.join("ac-screens").join(pair.merge).try_exists()?)
}

fn bound(evidence: &Value, pair: &Pair) -> bool {
    evidence["base"] == pair.base
        && evidence["head"] == pair.head
        && evidence["merge"] == pair.merge
        && evidence["tree"] == pair.tree
}

fn unavailable(evidence: &Value) -> bool {
    let Some(object) = evidence.as_object() else {
        return false;
    };
    evidence["outcome"] == "capture unavailable"
        && evidence["reason"]
            .as_str()
            .is_some_and(|reason| !reason.trim().is_empty())
        && object.keys().all(|key| {
            matches!(
                key.as_str(),
                "base" | "head" | "merge" | "tree" | "outcome" | "reason"
            )
        })
}

fn merge_lock(git: &Path, merge: &str) -> Result<fs::File> {
    let parent = git.join("ac-screen-locks");
    fs::create_dir_all(&parent)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(parent.join(merge))?;
    lock.lock()?;
    Ok(lock)
}

fn read_record(git: &Path, pair: &Pair, web: bool) -> Result<Value> {
    let dir = git.join("ac-screens").join(pair.merge);
    let evidence = if dir.try_exists()? {
        let saved: Value = serde_json::from_slice(&fs::read(dir.join("screens.json"))?)?;
        if saved["outcome"] == "capture unavailable" {
            if !bound(&saved, pair) {
                return Err(
                    "Unavailable screen record no longer matches the tested integration".into(),
                );
            }
            if !unavailable(&saved) {
                return Err("Incomplete or mixed unavailable screen record".into());
            }
            validate_unavailable_files(&dir, pair)?;
            saved
        } else {
            let actual = measure(&dir, pair, false)?;
            if actual != saved {
                return Err(
                    "Screen evidence no longer matches the tested integration and photographs"
                        .into(),
                );
            }
            actual
        }
    } else {
        Value::Null
    };
    if !generated::screens_ready(web, !evidence.is_null()) {
        return Err(format!(
            "Before continuing, run ac worker screens {} on the trusted Verify merge; capture may record its failure reason",
            pair.merge
        )
        .into());
    }
    Ok(evidence)
}

pub(super) fn read(git: &Path, pair: &Pair, web: bool) -> Result<Value> {
    read_record(git, pair, web)
}

fn write_unavailable_locked(git: &Path, pair: &Pair, reason: &str) -> Result<Value> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err("Capture failure has no reason".into());
    }
    let parent = git.join("ac-screens");
    fs::create_dir_all(&parent)?;
    let dir = parent.join(pair.merge);
    if dir.try_exists()? {
        return read_record(git, pair, true);
    }
    let evidence = json!({
        "base":pair.base,
        "head":pair.head,
        "merge":pair.merge,
        "tree":pair.tree,
        "outcome":"capture unavailable",
        "reason":reason,
    });
    let out = tempfile::Builder::new()
        .prefix(&format!("{}.", pair.merge))
        .tempdir_in(&parent)?;
    fs::write(
        out.path().join("screens.json"),
        serde_json::to_vec_pretty(&evidence)?,
    )?;
    match fs::rename(out.path(), &dir) {
        Ok(()) => Ok(evidence),
        Err(_) if dir.try_exists()? => read_record(git, pair, true),
        Err(error) => Err(error.into()),
    }
}

pub(super) fn lock(git: &Path, pair: &Pair) -> Result<fs::File> {
    merge_lock(git, pair.merge)
}

pub(super) fn unavailable_locked(git: &Path, pair: &Pair, reason: &str) -> Result<Value> {
    write_unavailable_locked(git, pair, reason)
}

#[cfg(test)]
pub(super) fn unavailable_for(git: &Path, pair: &Pair, reason: &str) -> Result<Value> {
    let _lock = merge_lock(git, pair.merge)?;
    write_unavailable_locked(git, pair, reason)
}

pub(super) fn changed(evidence: &Value) -> Option<bool> {
    evidence["images"]
        .as_array()
        .map(|images| !images.is_empty())
}

pub(super) fn requires_decision(evidence: &Value) -> bool {
    evidence["outcome"] == "capture unavailable" || changed(evidence).unwrap_or(false)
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
    }
    for (size, width, height) in SCREEN_SIZES {
        let mut pixels = vec![255; width * height * 3];
        let before = encode(&pixels, width, height)?;
        pixels[0] -= 1;
        let after = encode(&pixels, width, height)?;
        for page in SCREEN_PAGES {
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
    record(&out, pair).and_then(|evidence| {
        bind_side(&out.join("before"), pair, "before")?;
        bind_side(&out.join("after"), pair, "after")?;
        Ok(evidence)
    })
}
