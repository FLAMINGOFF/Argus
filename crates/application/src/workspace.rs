use crate::*;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Preferences {
    pub locale: String,
    pub timezone: String,
    pub theme: String,
    pub reduced_motion: bool,
    pub topics: Vec<String>,
    pub online: bool,
    pub muted: bool,
    pub daily: bool,
    pub weekly: bool,
    pub monthly: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            locale: "zh-CN".into(),
            timezone: "Australia/Melbourne".into(),
            theme: "system".into(),
            reduced_motion: false,
            topics: vec![],
            online: false,
            muted: false,
            daily: true,
            weekly: true,
            monthly: true,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub demo: bool,
    pub created_at: Time,
}

impl Store {
    pub fn is_demo(&self) -> Result<bool> {
        setting(&self.db, "demo")
    }
    pub fn preferences(&self) -> Result<Preferences> {
        setting(&self.db, "preferences")
    }
    pub fn save_preferences(&mut self, id: &str, p: Preferences, now: Time) -> Result<Preferences> {
        if !matches!(p.locale.as_str(), "zh-CN" | "en")
            || p.timezone.parse::<chrono_tz::Tz>().is_err()
            || !matches!(p.theme.as_str(), "system" | "light" | "dark")
            || p.topics.len() > 50
            || p.topics.iter().any(|t| !valid_id(t))
            || (p.online && self.is_demo()?)
        {
            return Err(err("invalid_preferences"));
        }
        once(&mut self.db, id, &digest("preferences", &p)?, now, |tx| {
            if !p.online {
                jobs::revoke(tx, None)?;
            }
            put(tx, "preferences", &p)?;
            audit(tx, now, "preferences", "workspace", "ok")?;
            Ok(p)
        })
    }
}
#[derive(Clone)]
pub struct WorkspaceRoot {
    pub(crate) root: PathBuf,
}
pub(crate) fn checked_dir(dir: &Path) -> Result<()> {
    if !dir.is_dir() || dir.is_symlink() {
        return Err(err("unsafe_path"));
    }
    Ok(())
}
pub(crate) fn private_dir(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    checked_dir(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}
impl WorkspaceRoot {
    pub fn new(dir: &Path) -> Result<Self> {
        let root = dir.join("workspaces");
        private_dir(&root)?;
        Ok(Self {
            root: root.canonicalize()?,
        })
    }
    pub(crate) fn dir(&self, id: &str) -> Result<PathBuf> {
        if id != "demo" && !Uuid::parse_str(id).is_ok_and(|u| u.to_string() == id) {
            return Err(err("invalid_workspace"));
        }
        let dir = self.root.join(id);
        checked_dir(&dir)?;
        Ok(dir)
    }
    pub fn list(&self) -> Result<Vec<Workspace>> {
        let mut out = vec![];
        for item in fs::read_dir(&self.root)? {
            let item = item?;
            let Some(id) = item.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if self.dir(&id).is_err() {
                continue;
            }
            let path = item.path().join("workspace.json");
            if path.is_file()
                && !path.is_symlink()
                && path.metadata()?.len() < 16_384
                && let Ok(w) = decode::<Workspace>(&fs::read_to_string(path)?)
                && w.id == id
                && w.demo == (id == "demo")
            {
                out.push(w)
            }
        }
        out.sort_by_key(|w| (!w.demo, w.created_at));
        Ok(out)
    }
    pub fn create(&self, request: &str, name: &str, demo: bool, now: Time) -> Result<Workspace> {
        if !valid_id(request) || !valid_id(name) || name.chars().count() > 64 {
            return Err(err("invalid_name"));
        }
        let id = if demo {
            "demo".into()
        } else {
            Uuid::new_v5(&Uuid::NAMESPACE_OID, request.as_bytes()).to_string()
        };
        if let Some(w) = self.list()?.into_iter().find(|w| w.id == id) {
            if w.name == name || demo {
                return Ok(w);
            }
            return Err(err("request_conflict"));
        }
        let directory = self.root.join(&id);
        let temp = tempfile::Builder::new()
            .prefix(".creating-")
            .tempdir_in(&self.root)?;
        let created_at = if demo { demo_clock()? } else { now };
        let workspace = Workspace {
            id: id.clone(),
            name: name.trim().into(),
            demo,
            created_at,
        };
        {
            let mut db = Store::open(&temp.path().join("workspace.sqlite"))?;
            put(&db.db, "workspace_id", &id)?;
            put(&db.db, "created_at", &created_at)?;
            put(&db.db, "demo", &demo)?;
            if demo {
                let mut batch = offline_example()?;
                for a in &mut batch.articles {
                    a.public = a.kind == argus_domain::Kind::Advisory;
                    a.redistributable = a.public;
                }
                db.ingest("example", "demo", &batch, created_at)?;
            }
        }
        fs::write(temp.path().join("workspace.json"), encode(&workspace)?)?;
        fs::rename(temp.path(), directory)?;
        Ok(workspace)
    }
    pub fn open(&self, id: &str) -> Result<Store> {
        let path = self.dir(id)?.join("workspace.sqlite");
        if !path.is_file() {
            return Err(err("missing_workspace"));
        }
        let store = Store::open(&path)?;
        if store.id()? != id || store.is_demo()? != (id == "demo") {
            return Err(err("workspace_mismatch"));
        }
        Ok(store)
    }
}
