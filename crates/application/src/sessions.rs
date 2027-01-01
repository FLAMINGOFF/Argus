//! SQLite closes and can remove the shared WAL files on its last close.
//! On Windows an overlapping open can then fail for every request in a
//! window. Keep one idle connection while the workspace is selected or
//! still has users. Each operation has its own validated connection and
//! transaction. User operations run outside the connection setup lock.
use crate::{Result, Store, WorkspaceRoot, err};
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Default)]
pub(crate) struct Sessions(Mutex<HashMap<String, Open>>);

struct Open {
    _idle: Store,
    users: usize,
    selected: bool,
}

// Rust drops fields in declaration order. The per-request connection must
// close before the last lease can close the idle connection under the lock.
pub(crate) struct Session<'a> {
    pub store: Store,
    _lease: Lease<'a>,
}

struct Lease<'a>(&'a Sessions, &'a str);

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        let Self(sessions, id) = *self;
        if let Ok(mut open) = sessions.0.lock()
            && let Some(slot) = open.get_mut(id)
        {
            slot.users -= 1;
            if slot.users == 0 && !slot.selected {
                open.remove(id);
            }
        }
    }
}

impl Sessions {
    pub fn open<'a>(
        &'a self,
        root: &WorkspaceRoot,
        id: &'a str,
        select: bool,
    ) -> Result<Session<'a>> {
        {
            let mut open = self.0.lock().map_err(|_| err("busy"))?;
            if !open.contains_key(id) {
                let idle = root.open(id)?;
                open.insert(
                    id.to_owned(),
                    Open {
                        _idle: idle,
                        users: 0,
                        selected: false,
                    },
                );
            }
            if select {
                open.retain(|key, slot| {
                    slot.selected = key == id;
                    slot.selected || slot.users != 0
                });
            }
            open.get_mut(id)
                .ok_or_else(|| err("missing_workspace"))?
                .users += 1;
        }
        let lease = Lease(self, id);
        // Always check the directory, file, workspace ID and demo flag
        // again. In particular, a cached connection never serves data.
        let store = root.open(id)?;
        Ok(Session {
            store,
            _lease: lease,
        })
    }

    /// Deselect only the specified workspace, or all when leaving the UI.
    pub fn leave(&self, only: Option<&str>) -> Result<()> {
        self.0.lock().map_err(|_| err("busy"))?.retain(|key, slot| {
            if only.is_none_or(|id| id == key) {
                slot.selected = false;
            }
            slot.selected || slot.users != 0
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_holds_active_jobs_only_and_keeps_validation() {
        let temp = tempfile::tempdir().unwrap();
        let root = WorkspaceRoot::new(temp.path()).unwrap();
        let now = crate::demo_clock().unwrap();
        let a = root.create("first", "First", false, now).unwrap();
        let b = root.create("second", "Second", false, now).unwrap();
        let sessions = Sessions::default();
        let selected = |id: &str| {
            let all = sessions.0.lock().unwrap();
            all.get(id).map(|w| (w.selected, w.users))
        };

        drop(sessions.open(&root, &a.id, true).unwrap());
        assert_eq!(selected(&a.id), Some((true, 0)));
        // A worker is still using A as the window switches to B.
        let job = sessions.open(&root, &a.id, false).unwrap();
        drop(sessions.open(&root, &b.id, true).unwrap());
        assert_eq!(selected(&a.id), Some((false, 1)));
        assert_eq!(selected(&b.id), Some((true, 0)));
        assert_eq!(job.store.id().unwrap(), a.id);
        assert!(sessions.open(&root, "../foreign", true).is_err());
        assert_eq!(selected(&b.id), Some((true, 0)));
        drop(job);
        assert_eq!(selected(&a.id), None);

        // Do not trust the idle handle if the persisted identity changes.
        let separate = root.open(&b.id).unwrap();
        crate::put(&separate.db, "workspace_id", &a.id).unwrap();
        assert!(matches!(
            sessions.open(&root, &b.id, true),
            Err(error) if error.code == "workspace_mismatch"
        ));
        assert_eq!(selected(&b.id), Some((true, 0)));
        drop(separate);
        sessions.leave(None).unwrap();
        assert!(sessions.0.lock().unwrap().is_empty());
    }
}
