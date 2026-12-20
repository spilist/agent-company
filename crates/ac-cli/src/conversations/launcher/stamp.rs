use super::{Result, SOURCE_MARKS, source_files, sources};
use sha2_10::{Digest, Sha256};
use std::{
    env, fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub(super) fn link_and_target_stamp(files: &[PathBuf]) -> Result<String> {
    let mut stamp = String::new();
    for path in files {
        for m in [path.symlink_metadata()?, path.metadata()?] {
            stamp.push_str(&format!(
                "{} {} {} {} {} {} {}\n",
                path.display(),
                m.len(),
                m.ino(),
                m.mtime(),
                m.mtime_nsec(),
                m.ctime(),
                m.ctime_nsec()
            ));
        }
    }
    Ok(stamp)
}

pub(super) fn source_stamp() -> Result<String> {
    link_and_target_stamp(&source_files()?)
}
fn remembered(mark: &Path, record: &str, confirm: impl FnOnce() -> bool) -> bool {
    if fs::read_to_string(mark).is_ok_and(|seen| seen == record) {
        return true;
    }
    if !confirm() {
        return false;
    }
    let _ = mark
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(mark, record));
    true
}
pub(super) fn source_fresh(dir: &Path, checkout: &Path, stamp: &Result<String>) -> bool {
    let (Ok(stamp), Ok(saved)) = (stamp, fs::read_to_string(dir.join("source.manifest"))) else {
        return false;
    };
    let mut who = Sha256::new();
    who.update(checkout.as_os_str().as_encoded_bytes());
    let mark = Path::new(SOURCE_MARKS).join(format!("{:x}", who.finalize()));
    let record = crate::storage::digest(format!("{}\n{saved}\n{stamp}", dir.display()).as_bytes());
    remembered(&mark, &record, || {
        let hashed = env::current_dir().ok().and_then(|back| {
            env::set_current_dir(checkout).ok()?;
            let hashed = sources();
            env::set_current_dir(back).ok()?;
            hashed.ok()
        });
        hashed.is_some_and(|now| now == saved)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_confirmed_record_is_trusted_until_the_record_changes() {
        let temp = tempfile::tempdir().unwrap();
        let mark = temp.path().join("marks/checkout");
        let calls = Cell::new(0);
        let confirm = |ok: bool| {
            let calls = &calls;
            move || {
                calls.set(calls.get() + 1);
                ok
            }
        };
        assert!(remembered(&mark, "one", confirm(true)));
        assert!(remembered(&mark, "one", confirm(false)));
        assert_eq!(calls.get(), 1, "the second hook must not confirm again");
        assert!(!remembered(&mark, "two", confirm(false)));
        assert_eq!(calls.get(), 2, "a changed record must be confirmed anew");
        assert!(
            !remembered(&mark, "two", confirm(false)),
            "a refused record is never remembered"
        );
        assert_eq!(calls.get(), 3);
        assert!(
            remembered(&mark, "one", confirm(false)),
            "the old record still stands"
        );
    }

    #[test]
    fn rewriting_a_source_changes_its_stamp_even_at_the_same_size() {
        let temp = tempfile::tempdir().unwrap();
        let (a, b) = (temp.path().join("a.rs"), temp.path().join("b.rs"));
        fs::write(&a, "fn one() {}").unwrap();
        fs::write(&b, "fn two() {}").unwrap();
        let files = [a.clone(), b];
        let before = link_and_target_stamp(&files).unwrap();
        assert_eq!(
            link_and_target_stamp(&files).unwrap(),
            before,
            "reading changes nothing"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(&a, "fn uno() {}").unwrap();
        assert_ne!(link_and_target_stamp(&files).unwrap(), before);
        assert!(link_and_target_stamp(&[temp.path().join("gone.rs")]).is_err());
    }

    #[test]
    fn changing_the_target_of_a_linked_source_changes_its_stamp_though_the_link_does_not() {
        let temp = tempfile::tempdir().unwrap();
        let (target, link) = (temp.path().join("real.rs"), temp.path().join("link.rs"));
        fs::write(&target, "fn one() {}").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let files = [link.clone()];
        let before = link_and_target_stamp(&files).unwrap();
        let link_before = link.symlink_metadata().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(&target, "fn two() {}").unwrap();
        let link_after = link.symlink_metadata().unwrap();
        assert_eq!(
            (
                link_before.ino(),
                link_before.mtime_nsec(),
                link_before.len()
            ),
            (link_after.ino(), link_after.mtime_nsec(), link_after.len()),
            "the link itself did not change"
        );
        assert_ne!(link_and_target_stamp(&files).unwrap(), before);
        fs::remove_file(&target).unwrap();
        assert!(
            link_and_target_stamp(&files).is_err(),
            "a dangling link is never fresh"
        );
    }
}
