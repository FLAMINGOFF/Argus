//! A preview owns one active attempt. Polling and cancellation never wait for
//! the SQLite writer. An acknowledged cancellation precedes the commit gate.
use crate::*;
use std::{sync::Mutex, time::Instant};

#[derive(Clone, Debug, Serialize)]
pub struct ImportProgress {
    pub phase: &'static str,
    pub completed: usize,
    pub total: usize,
    pub projection_ms: f64,
    pub error: Option<String>,
    #[serde(skip)]
    attempt: String,
}
impl ImportProgress {
    pub(crate) fn running(&self) -> bool {
        matches!(
            self.phase,
            "checking" | "writing" | "recomputing" | "cancelling" | "committing"
        )
    }
}
#[derive(Debug)]
pub(crate) struct ImportJob(Mutex<ImportProgress>);

impl Default for ImportJob {
    fn default() -> Self {
        Self(Mutex::new(ImportProgress {
            phase: "ready",
            completed: 0,
            total: 0,
            projection_ms: 0.,
            error: None,
            attempt: String::new(),
        }))
    }
}

impl ImportJob {
    pub(crate) fn status(&self) -> Result<ImportProgress> {
        Ok(self.0.lock().map_err(|_| err("busy"))?.clone())
    }
    pub(crate) fn cancel(&self, attempt: &str) -> Result<bool> {
        let mut state = self.0.lock().map_err(|_| err("busy"))?;
        let cancelled = state.attempt == attempt
            && matches!(
                state.phase,
                "checking" | "writing" | "recomputing" | "cancelling"
            );
        if cancelled {
            state.phase = "cancelling";
        }
        Ok(cancelled)
    }
    pub(crate) fn advance(
        &self,
        phase: &'static str,
        completed: usize,
        total: usize,
    ) -> Result<()> {
        let mut state = self.0.lock().map_err(|_| err("busy"))?;
        if state.phase == "cancelling" {
            return Err(err("cancelled"));
        }
        state.completed = completed;
        state.total = total;
        state.phase = phase;
        Ok(())
    }
    pub(crate) fn commit_gate(&self, start: Instant) -> Result<()> {
        let mut state = self.0.lock().map_err(|_| err("busy"))?;
        if state.phase == "cancelling" {
            return Err(err("cancelled"));
        }
        state.phase = "committing";
        state.completed = state.total;
        state.projection_ms = start.elapsed().as_secs_f64() * 1000.;
        Ok(())
    }
    pub(crate) fn run(&self, attempt: &str, work: impl FnOnce() -> Result<Stats>) -> Result<Stats> {
        if !valid_id(attempt) {
            return Err(err("missing_request_id"));
        }
        {
            let mut state = self.0.lock().map_err(|_| err("busy"))?;
            if state.running() {
                return Err(err("busy"));
            }
            *state = ImportProgress {
                phase: "checking",
                completed: 0,
                total: 0,
                projection_ms: 0.,
                error: None,
                attempt: attempt.to_owned(),
            };
        }
        let result = work();
        let mut state = self.0.lock().map_err(|_| err("busy"))?;
        state.error = result.as_ref().err().map(|e| e.code.clone());
        state.phase = match state.error.as_deref() {
            None => "done",
            Some("cancelled") => "cancelled",
            _ => "failed",
        };
        result
    }
}
