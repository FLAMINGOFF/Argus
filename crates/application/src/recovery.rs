//! Passphrase-protected, streaming, versioned personal backups. There are no
//! archive paths: only a database and a sequence of content-addressed PDFs.
use crate::*;
use age::secrecy::SecretString;
use rusqlite::OpenFlags;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{BufReader, Read, Write},
    path::Path,
};
use tempfile::TempDir;

const MAGIC: &[u8] = b"ARGUS-PERSONAL-1\n";
const LIMIT: u64 = 16 * 1024 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    schema: i64,
    db_size: u64,
    db_hash: String,
    files: Vec<(String, u64)>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupInfo {
    pub schema: i64,
    pub bytes: u64,
    pub digest: String,
    pub files: usize,
    pub at: Time,
}

pub(crate) fn file_hash(path: &Path) -> Result<String> {
    let mut sum = Sha256::new();
    std::io::copy(&mut File::open(path)?, &mut sum)?;
    Ok(format!("{:x}", sum.finalize()))
}
fn open_readonly(path: &Path) -> Result<Connection> {
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON; PRAGMA foreign_keys=ON;")?;
    Ok(db)
}
fn attachments(db: &Connection) -> Result<Vec<(String, u64)>> {
    let mut q = db.prepare("SELECT DISTINCT digest,size FROM attachment ORDER BY digest,size")?;
    let mut files = vec![];
    for row in q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))? {
        files.push(row?)
    }
    Ok(files)
}
fn check_size(head: &Header) -> Result<()> {
    if head.schema > SCHEMA {
        return Err(err("newer_schema"));
    }
    if head.schema < 1
        || head.db_size < 512
        || head.db_size > LIMIT
        || head.files.len() > 10000
        || head.db_hash.len() != 64
    {
        return Err(err("corrupt_backup"));
    }
    let mut bytes = head.db_size;
    let mut previous = "";
    for (digest, size) in &head.files {
        if digest.len() != 64
            || !digest.bytes().all(|b| b.is_ascii_hexdigit())
            || digest.as_str() <= previous
            || *size > MAX_DOWNLOAD as u64
        {
            return Err(err("corrupt_backup"));
        }
        previous = digest;
        bytes += size;
    }
    if bytes > LIMIT {
        return Err(err("backup_size"));
    }
    Ok(())
}
fn passphrase(secret: String) -> Result<SecretString> {
    let value = SecretString::from(secret);
    use age::secrecy::ExposeSecret;
    if value.expose_secret().trim().chars().count() < 12 || value.expose_secret().len() > 1024 {
        return Err(err("weak_passphrase"));
    }
    Ok(value)
}
impl Store {
    /// Snapshot the WAL consistently. Plaintext staging stays beside the
    /// private database. The user-selected directory only receives ciphertext.
    pub fn backup(
        &mut self,
        request: &str,
        secret: String,
        path: &Path,
        at: Time,
    ) -> Result<BackupInfo> {
        validate_extension(path, "age")?;
        if self.is_demo()? {
            return Err(err("access_denied"));
        }
        let value = passphrase(secret)?;
        if !valid_id(request) {
            return Err(err("missing_request_id"));
        }
        let parent = path.parent().ok_or_else(|| err("unsafe_path"))?;
        checked_dir(parent)?;
        let workspace_dir = self
            .db
            .path()
            .map(Path::new)
            .and_then(Path::parent)
            .filter(|d| d.is_dir())
            .ok_or_else(|| err("missing_workspace"))?;
        if parent
            .canonicalize()?
            .starts_with(workspace_dir.canonicalize()?)
        {
            return Err(err("unsafe_path"));
        }
        let key = digest("backup", &hash(path.as_os_str().as_encoded_bytes()))?;
        if let Some((old, body)) = self
            .db
            .query_row(
                "SELECT digest,body FROM receipt WHERE id=?",
                [request],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?
        {
            if old != key {
                return Err(err("request_conflict"));
            }
            return decode(&body);
        }
        if path.exists() || path.is_symlink() {
            return Err(err("file_exists"));
        }
        let staging = tempfile::Builder::new()
            .prefix(".snapshot-")
            .tempdir_in(workspace_dir)?;
        let snapshot = staging.path().join("snapshot.sqlite");
        online_copy(&self.db, &snapshot)?;
        let db = open_readonly(&snapshot)?;
        let files = attachments(&db)?;
        drop(db);
        let head = Header {
            schema: SCHEMA,
            db_size: snapshot.metadata()?.len(),
            db_hash: file_hash(&snapshot)?,
            files,
        };
        check_size(&head)?;
        let mut recipient = age::scrypt::Recipient::new(value);
        recipient.set_work_factor(17);
        let encryptor = age::Encryptor::with_recipients(std::iter::once(&recipient as _))
            .map_err(|_| err("backup_failed"))?;
        let mut temp = tempfile::Builder::new()
            .prefix(".argus-backup-")
            .tempfile_in(parent)?;
        let mut output = encryptor.wrap_output(temp.as_file_mut())?;
        let metadata = serde_json::to_vec(&head)?;
        output.write_all(MAGIC)?;
        output.write_all(&(metadata.len() as u32).to_be_bytes())?;
        output.write_all(&metadata)?;
        if std::io::copy(&mut File::open(&snapshot)?, &mut output)? != head.db_size {
            return Err(err("file_changed"));
        }
        for (sha, size) in &head.files {
            let bytes = load_pdf(&self.db, sha)?;
            if *size != bytes.len() as u64 {
                return Err(err("broken_attachment"));
            }
            output.write_all(&bytes)?;
        }
        output.finish()?.sync_all()?;
        let info = BackupInfo {
            schema: SCHEMA,
            bytes: temp.as_file().metadata()?.len(),
            digest: file_hash(temp.path())?,
            files: head.files.len(),
            at,
        };
        once(&mut self.db, request, &key, at, |tx| {
            audit(tx, at, "backup", "workspace", "encrypted")?;
            temp.persist_noclobber(path)
                .map_err(|e| Error::from(e.error))?;
            Ok(info)
        })
    }
}

fn extract_file(input: &mut impl Read, path: &Path, length: u64, digest: &str) -> Result<()> {
    let mut output = File::create_new(path)?;
    let written = std::io::copy(&mut input.take(length), &mut output).map_err(|e| {
        if e.kind() == std::io::ErrorKind::StorageFull {
            Error::from(e)
        } else {
            err("corrupt_backup")
        }
    })?;
    output.sync_all()?;
    drop(output);
    if written != length || file_hash(path)? != digest {
        return Err(err("corrupt_backup"));
    }
    Ok(())
}
fn schema(db: &Connection) -> Result<Vec<String>> {
    let mut q = db.prepare("SELECT coalesce(sql,'') FROM sqlite_schema ORDER BY type,name")?;
    Ok(q.query_map([], |r| r.get::<_, String>(0))?
        .collect::<std::result::Result<_, _>>()?)
}
fn validate_schema(path: &Path, version: i64) -> Result<()> {
    let db = open_readonly(path)?;
    let actual: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if actual != version || !(1..=SCHEMA).contains(&version) {
        return Err(err("corrupt_backup"));
    }
    let expected = Connection::open_in_memory()?;
    for step in crate::store::MIGRATIONS.iter().take(actual as usize) {
        expected.execute_batch(step)?;
    }
    // Do not trust a database merely because a passphrase decrypted it.
    if schema(&db)? != schema(&expected)? {
        return Err(err("unexpected_schema"));
    }
    integrity(&db)
}
fn unpack(temp: &TempDir, path: &Path, secret: SecretString) -> Result<Header> {
    validate_extension(path, "age")?;
    if !path.is_file()
        || path.ancestors().any(|p| p.is_symlink())
        || path.metadata()?.len() > LIMIT + 8 * 1024 * 1024
    {
        return Err(err("corrupt_backup"));
    }
    let file = BufReader::new(File::open(path)?);
    let decryptor = age::Decryptor::new_buffered(file).map_err(|_| err("corrupt_backup"))?;
    if !decryptor.is_scrypt() {
        return Err(err("backup_type"));
    }
    let mut identity = age::scrypt::Identity::new(secret);
    identity.set_max_work_factor(19);
    let mut reader = decryptor
        .decrypt(std::iter::once(&identity as _))
        .map_err(|_| err("backup_unlock"))?;
    let mut prefix = vec![0; MAGIC.len()];
    reader
        .read_exact(&mut prefix)
        .map_err(|_| err("corrupt_backup"))?;
    if prefix != MAGIC {
        return Err(err("backup_type"));
    }
    let mut n = [0u8; 4];
    reader
        .read_exact(&mut n)
        .map_err(|_| err("corrupt_backup"))?;
    let n = u32::from_be_bytes(n) as usize;
    if n > 1024 * 1024 {
        return Err(err("corrupt_backup"));
    }
    let mut metadata = vec![0; n];
    reader
        .read_exact(&mut metadata)
        .map_err(|_| err("corrupt_backup"))?;
    let head: Header = serde_json::from_slice(&metadata).map_err(|_| err("corrupt_backup"))?;
    check_size(&head)?;
    let db = temp.path().join("workspace.sqlite");
    extract_file(&mut reader, &db, head.db_size, &head.db_hash)?;
    let objects = temp.path().join("objects");
    private_dir(&objects)?;
    for (digest, size) in &head.files {
        extract_file(&mut reader, &objects.join(digest), *size, digest)?;
    }
    // Reading to EOF authenticates the last age chunk, even at exact boundaries.
    if reader.read(&mut [0]).map_err(|_| err("corrupt_backup"))? != 0 {
        return Err(err("corrupt_backup"));
    }
    validate_schema(&db, head.schema)?;
    Ok(head)
}
impl WorkspaceRoot {
    pub fn restore(
        &self,
        request: &str,
        name: &str,
        path: &Path,
        secret: String,
        at: Time,
    ) -> Result<Workspace> {
        let secret = passphrase(secret)?;
        if !valid_id(request) || !valid_id(name) || name.chars().count() > 64 {
            return Err(err("invalid_name"));
        }
        let temp = tempfile::Builder::new()
            .prefix(".restore-")
            .tempdir_in(&self.root)?;
        let head = unpack(&temp, path, secret)?;
        let id = Uuid::new_v5(
            &Uuid::NAMESPACE_OID,
            format!("restore/{request}").as_bytes(),
        )
        .to_string();
        let identity = digest("restore", &(&head.db_hash, name))?;
        let dest = self.root.join(&id);
        if dest.exists() {
            let other = self.open(&id)?;
            if setting::<String>(&other.db, "restore_identity")? != identity {
                return Err(err("request_conflict"));
            }
            return self
                .list()?
                .into_iter()
                .find(|w| w.id == id)
                .ok_or_else(|| err("workspace_mismatch"));
        }
        let ws = Workspace {
            id: id.clone(),
            name: name.trim().into(),
            demo: false,
            created_at: at,
        };
        {
            let mut store = Store::open(&temp.path().join("workspace.sqlite"))?;
            if store.is_demo()? || attachments(&store.db)? != head.files {
                return Err(err("corrupt_backup"));
            }
            let mut pref = store.preferences()?;
            let mut config = store.model_config()?;
            pref.online = false;
            config.mode = Mode::Off;
            let tx = store
                .db
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            put(&tx, "workspace_id", &id)?;
            put(&tx, "preferences", &pref)?;
            put(&tx, "model_config", &config)?;
            put(&tx, "restore_identity", &identity)?;
            tx.execute_batch("UPDATE job SET status='cancelled',cancelled=1,error='interrupted',lease_until=NULL WHERE status IN ('running','retry');
                 UPDATE artifact SET result='interrupted' WHERE result='running';")?;
            // Check immutable references and attachment metadata before publication.
            if tx.prepare("SELECT 1 FROM revision r LEFT JOIN event_ref e ON e.ref=r.id WHERE e.ref IS NULL LIMIT 1")?.exists([])? ||
            tx.prepare("SELECT 1 FROM revision r LEFT JOIN attachment a ON a.id=r.id WHERE json_extract(r.body,'$.meta.pdf') IS NOT NULL AND coalesce(a.digest,'')<>json_extract(r.body,'$.meta.pdf') LIMIT 1")?.exists([])?{
                return Err(err("corrupt_backup"))
            }
            check_projection(&tx)?;
            audit(&tx, at, "restore", "workspace", "offline")?;
            tx.commit()?;
            store.db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
        }
        fs::write(temp.path().join("workspace.json"), encode(&ws)?)?;
        fs::rename(temp.path(), dest)?;
        Ok(ws)
    }
}
fn check_projection(db: &Connection) -> Result<()> {
    integrity(db)?;
    db.execute("INSERT INTO search(search) VALUES('integrity-check')", [])
        .map_err(|_| err("corrupt_backup"))?;
    let (actual, expected): (i64, i64) = db.query_row(
        "SELECT (SELECT count(*) FROM search),(SELECT count(*) FROM revision)",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if actual != expected {
        return Err(err("corrupt_backup"));
    }
    Ok(())
}

impl Store {
    /// No device identifiers, user-supplied text, paths, endpoints, API
    /// credentials, request bodies or correspondence in diagnostic exports.
    pub fn diagnostic_counts(&self, at: Time) -> Result<Value> {
        let count = |sql: &str| -> Result<u64> { Ok(self.db.query_row(sql, [], |r| r.get(0))?) };
        let (last,held):(Option<i64>,i64)=self.db.query_row("SELECT (SELECT max(at) FROM sync_run WHERE result='ok'),(SELECT coalesce(sum(amount),0) FROM budget_entry WHERE status IN ('reserved','reconcile'))",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
        Ok(json!({
            "version":env!("CARGO_PKG_VERSION"),"schema":SCHEMA,"os":std::env::consts::OS,
            "generated_at":at,"events":count("SELECT count(*) FROM event_view")?,
            "revisions":count("SELECT count(*) FROM revision")?,
            "snapshots":count("SELECT count(*) FROM snapshot")?,
            "assessments":count("SELECT count(*) FROM assessment")?,
            "open":count("SELECT count(*) FROM task WHERE json_extract(body,'$.outstanding')")?,
            "attachments":count("SELECT count(*) FROM attachment")?,
            "notes":count("SELECT count(*) FROM note")?,
            "reports":count("SELECT count(*) FROM report")?,
            "edges":count("SELECT count(*) FROM edge")?,
            "quarantined":count("SELECT count(*) FROM quarantine")?,
            "failed_jobs":count("SELECT count(*) FROM job WHERE status='failed'")?,
            "export_failures":count("SELECT count(*) FROM artifact WHERE result NOT IN ('running','saved','duplicate','cancelled')")?,
            "reserved_micro_usd":held,"last_success":last.map(from_micros).transpose()?,
            "lag_seconds":last.map(|v|at.timestamp_micros().saturating_sub(v).max(0)/1_000_000),
        }))
    }
}
impl WorkspaceRoot {
    /// Refuse to touch unfamiliar files. An exclusive application lock covers
    /// this check and cleanup, including jobs that might otherwise reopen it.
    pub fn remove_personal(&self, id: &str, confirmation: &str, host: &dyn Host) -> Result<()> {
        let info = self
            .list()?
            .into_iter()
            .find(|w| w.id == id)
            .ok_or_else(|| err("missing_workspace"))?;
        if info.demo || info.name != confirmation {
            return Err(err("confirmation_required"));
        }
        let dir = self.dir(id)?;
        let store = self.open(id)?;
        if store
            .db
            .prepare("SELECT 1 FROM job WHERE status='running' LIMIT 1")?
            .exists([])?
        {
            return Err(err("busy"));
        }
        let known: std::collections::BTreeMap<_, _> = attachments(&store.db)?.into_iter().collect();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let ty = entry.file_type()?;
            let name = entry
                .file_name()
                .to_str()
                .ok_or_else(|| err("unexpected_file"))?
                .to_owned();
            if ty.is_file()
                && matches!(
                    name.as_str(),
                    "workspace.sqlite"
                        | "workspace.sqlite-wal"
                        | "workspace.sqlite-shm"
                        | "workspace.sqlite-journal"
                        | "workspace.json"
                )
            {
                continue;
            }
            if ty.is_file()
                && name.starts_with("workspace.pre-v")
                && name.ends_with(".sqlite")
                && let Some((bytes, sha)) =
                    setting::<Option<(u64, String)>>(&store.db, &format!("migration_copy/{name}"))?
                && entry.metadata()?.len() == bytes
                && file_hash(&entry.path())? == sha
            {
                continue;
            }
            if ty.is_dir() && name == "objects" {
                for item in fs::read_dir(entry.path())? {
                    let item = item?;
                    let digest = item.file_name();
                    let digest = digest.to_str().ok_or_else(|| err("unexpected_file"))?;
                    let size = known.get(digest).ok_or_else(|| err("unexpected_file"))?;
                    if !item.file_type()?.is_file()
                        || *size > MAX_DOWNLOAD as u64
                        || *size != item.metadata()?.len()
                        || file_hash(&item.path())? != digest
                    {
                        return Err(err("unexpected_file"));
                    }
                }
                continue;
            }
            return Err(err("unexpected_file"));
        }
        drop(store);
        host.clear_key(id)?;
        let quarantine = self.root.join(format!(".deleting-{}", Uuid::new_v4()));
        fs::rename(&dir, &quarantine)?;
        fs::remove_dir_all(&quarantine)?;
        Ok(())
    }
}
