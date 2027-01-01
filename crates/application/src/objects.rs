//! Crash-safe, content-addressed originals. SQLite's IMMEDIATE transaction
//! serializes staging and recovery across processes. A hard link publishes a
//! complete file atomically and keeps proof of ownership until commit.
use crate::*;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

fn directory(db: &Connection) -> Option<PathBuf> {
    db.path()
        .map(Path::new)
        .and_then(Path::parent)
        .map(|p| p.join("objects"))
}
pub(crate) fn managed_objects(db: &Connection) -> Result<PathBuf> {
    let path = directory(db).ok_or_else(|| err("missing_workspace"))?;
    private_dir(&path)?;
    Ok(path)
}
fn valid_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
pub(crate) fn load_pdf(db: &Connection, digest: &str) -> Result<Vec<u8>> {
    if !valid_digest(digest) {
        return Err(err("broken_attachment"));
    }
    let data = read_selected(&managed_objects(db)?.join(digest), MAX_DOWNLOAD)
        .map_err(|_| err("broken_attachment"))?;
    if hash(&data) != digest {
        return Err(err("broken_attachment"));
    }
    Ok(data)
}
fn stage(db: &Connection, dir: &Path) -> Result<PathBuf> {
    let id: String = setting(db, "workspace_id")?;
    Ok(dir.join(format!(".pending-{}", &hash(id)[..16])))
}
#[cfg(unix)]
fn sync_dir(dir: &Path) -> Result<()> {
    fs::File::open(dir)?.sync_all()?;
    Ok(())
}
#[cfg(not(unix))]
fn sync_dir(_: &Path) -> Result<()> {
    Ok(())
}

pub(crate) fn store_pdf(tx: &Transaction<'_>, digest: &str, data: &[u8]) -> Result<()> {
    if hash(data) != digest {
        return Err(err("file_changed"));
    }
    let dir = managed_objects(tx)?;
    let object = dir.join(digest);
    if object.is_symlink() {
        return Err(err("unsafe_path"));
    }
    if object.try_exists()? {
        load_pdf(tx, digest)?;
        return Ok(());
    }
    // Same volume. The only visible final name is a verified, complete file.
    let work = stage(tx, &dir)?;
    private_dir(&work)?;
    let mut temp = tempfile::Builder::new()
        .prefix(&format!("{digest}-"))
        .rand_bytes(16)
        .tempfile_in(&work)?;
    temp.write_all(data)?;
    temp.as_file().sync_all()?;
    if hash(read_selected(temp.path(), MAX_DOWNLOAD)?) != digest {
        return Err(err("write_failed"));
    }
    let (handle, source) = temp.keep().map_err(|e| Error::from(e.error))?;
    drop(handle);
    sync_dir(&work)?;
    sync_dir(&dir)?;
    fs::hard_link(&source, &object).map_err(|e| {
        if e.kind() == std::io::ErrorKind::Unsupported {
            err("hard_link_required")
        } else {
            Error::from(e)
        }
    })?;
    sync_dir(&dir)?;
    Ok(())
}

pub(crate) fn recover_objects(db: &mut Connection) -> Result<()> {
    let Some(dir) = directory(db) else {
        return Ok(());
    };
    if !dir.try_exists()? {
        return Ok(());
    }
    checked_dir(&dir)?;
    let work = stage(db, &dir)?;
    if !work.try_exists()? {
        return Ok(());
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if !work.try_exists()? {
        return Ok(());
    }
    checked_dir(&work)?;
    let mut removed = 0;
    for entry in fs::read_dir(&work)? {
        let entry = entry?;
        let file = entry.file_name();
        let Some((digest, tail)) = file.to_str().and_then(|s| s.split_once('-')) else {
            continue;
        };
        if !valid_digest(digest)
            || tail.len() != 16
            || !tail.bytes().all(|c| c.is_ascii_alphanumeric())
            || !entry.file_type()?.is_file()
        {
            continue;
        }
        let object = dir.join(digest);
        let temp = entry.path();
        // Never sweep the object directory by name alone. A replaced path,
        // independent copy, symlink or a valid committed reference is retained.
        if !object.is_symlink()
            && object.is_file()
            && same_file::is_same_file(&object, &temp)?
            && !tx
                .prepare_cached("SELECT 1 FROM attachment WHERE digest=? LIMIT 1")?
                .exists([digest])?
            && hash(read_selected(&temp, MAX_DOWNLOAD)?) == digest
        {
            fs::remove_file(&object)?;
            sync_dir(&dir)?;
            removed += 1;
        }
        fs::remove_file(&temp)?;
    }
    if fs::read_dir(&work)?.next().is_none() {
        fs::remove_dir(&work)?;
    }
    if removed > 0 {
        audit(
            &tx,
            chrono::Utc::now().fixed_offset(),
            "attachment_cleanup",
            "workspace",
            "recovered",
        )?;
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn published_or_replaced_object_survives_interrupted_cleanup() {
        let tmp = tempfile::tempdir().unwrap();
        let mut db = Store::open(&tmp.path().join("workspace.sqlite")).unwrap();
        let root = managed_objects(&db.db).unwrap();
        let work = stage(&db.db, &root).unwrap();
        let digest = hash(b"first");
        let name = root.join(&digest);
        {
            let tx = db
                .db
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            store_pdf(&tx, &digest, b"first").unwrap();
            tx.execute(
                "INSERT INTO attachment VALUES('paper',?1,5,'application/pdf')",
                [&digest],
            )
            .unwrap();
            tx.commit().unwrap();
        }
        assert!(work.is_dir());
        recover_objects(&mut db.db).unwrap();
        assert_eq!(fs::read(&name).unwrap(), b"first");
        assert!(!work.exists());
        let another = hash(b"second");
        let path = root.join(&another);
        {
            let tx = db
                .db
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            store_pdf(&tx, &another, b"second").unwrap();
            tx.rollback().unwrap();
        }
        // Same content, but a different physical file. It cannot be reclaimed.
        fs::rename(&path, tmp.path().join("moved")).unwrap();
        fs::write(&path, b"second").unwrap();
        let unrelated = work.join("unrelated");
        fs::write(&unrelated, b"independent").unwrap();
        #[cfg(unix)]
        let link = work.join(format!("{digest}-0000000000000000"));
        #[cfg(unix)]
        std::os::unix::fs::symlink(&name, &link).unwrap();
        recover_objects(&mut db.db).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        assert_eq!(fs::read(&unrelated).unwrap(), b"independent");
        #[cfg(unix)]
        assert!(link.is_symlink());
    }
}
