//! A position in an append-only, descending archive. New rows are kept out of
//! an active traversal, including imports back-dated before the last entry.
use crate::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};

#[derive(Serialize, Deserialize)]
pub(crate) struct Position {
    pub through: i64,
    pub snapshot: i64,
    pub cutoff: i64,
    pub revision: i64,
    pub id: String,
    binding: String,
}
impl Position {
    pub fn start(
        workspace: &str,
        scope: &str,
        cursor: Option<&str>,
        maximum: i64,
        now: i64,
    ) -> Result<Self> {
        let binding = digest(scope, &workspace)?;
        if let Some(raw) = cursor {
            if raw.len() > 1024 {
                return Err(err("invalid_cursor"));
            }
            let p: Self = serde_json::from_slice(
                &URL_SAFE_NO_PAD
                    .decode(raw)
                    .map_err(|_| err("invalid_cursor"))?,
            )
            .map_err(|_| err("invalid_cursor"))?;
            if p.binding != binding || p.through > maximum || p.through < 1 || p.snapshot > now {
                return Err(err("stale_cursor"));
            }
            Ok(p)
        } else {
            Ok(Self {
                through: maximum,
                snapshot: now,
                cutoff: i64::MAX,
                revision: i64::MAX,
                id: String::new(),
                binding,
            })
        }
    }
    pub fn token(&self) -> Result<String> {
        Ok(URL_SAFE_NO_PAD.encode(encode(self)?))
    }
}
