use super::*;
use crate::team::{Scope, Window};
use argus_domain::{Action, Applicability, Decision, State, Task, replay, transition};

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct TeamTask {
    #[serde(flatten)]
    pub task: Task,
    pub submitted_by: Option<String>,
    pub reviewed_by: Option<String>,
    pub review_ready: bool,
    // Derived from machine evidence, separate from user versions.
    basis: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Change {
    action: String,
    expected_version: u64,
    reason: String,
    evidence_refs: Vec<String>,
    until: Option<Time>,
    selected_ref: Option<String>,
}
impl TeamTask {
    fn expired(&self) -> bool {
        self.task.until.is_some_and(|t| t <= now())
    }
    fn public(&self, blocked: bool) -> Value {
        let mut v = json!(self);
        v.as_object_mut().unwrap().remove("basis");
        v["review_blocked"] = json!(blocked && self.task.state == State::PendingVerification);
        if self.expired() {
            v["state"] = json!("needs_review");
            v["outstanding"] = json!(true);
            v["expired"] = json!(true);
        }
        v
    }
}
impl Scope<'_, '_> {
    async fn store_task(&self, item: &TeamTask) -> Result<()> {
        let t = &item.task;
        let affected=self.tx.execute("INSERT INTO argus_task(ws,id,event,revision,snapshot,component,version,body)
          VALUES($1,$2,$3,$4,$5,$6,$7,$8) ON CONFLICT(ws,id) DO UPDATE SET
          revision=excluded.revision,snapshot=excluded.snapshot,version=excluded.version,body=excluded.body
          WHERE argus_task.version=excluded.version-1",&[&self.ws,&t.id,&t.event_id,&t.advisory_ref,&t.inventory_ref,&t.component_key,&(t.row_version as i64),&json!(item)]).await?;
        if affected != 1 {
            return Err(conflict("version_conflict"));
        }
        Ok(())
    }
    pub async fn recalculate(&self, event: &str) -> Result<Vec<String>> {
        let batch = self.batch(event, now()).await?;
        let projected = replay(&batch, &[], &[], now());
        let mut changed = vec![];
        for mut t in projected.tasks {
            let prior: Option<TeamTask> = self
                .tx
                .query_opt(
                    "SELECT body FROM argus_task WHERE ws=$1 AND id=$2 FOR UPDATE",
                    &[&self.ws, &t.id],
                )
                .await?
                .map(|r| stored(r.get(0)))
                .transpose()?;
            let basis = hash(
                json!([
                    t.evidence_refs,
                    t.fixed,
                    t.applicability,
                    t.installed,
                    t.advisory_ref,
                    t.priority,
                    t.state
                ])
                .to_string(),
            );
            if prior
                .as_ref()
                .is_some_and(|old| old.basis == basis && !old.expired())
            {
                continue;
            }
            let mut submitted_by = None;
            let mut review_ready = false;
            if let Some(old) = &prior {
                t.row_version = old.task.row_version + 1;
                t.owner = old.task.owner.clone();
                if old.task.state == State::PendingVerification {
                    submitted_by = old.submitted_by.clone()
                }
                if t.applicability == Applicability::Affected && old.task.state == State::InProgress
                {
                    t.state = State::InProgress
                }
                if t.applicability == Applicability::Affected && old.task.state == State::Verified {
                    t.state = State::Reopened
                }
            } else {
                t.row_version = 1;
            }
            // A clean assessment is evidence for a second person. It cannot close
            // an outstanding team task or invalidate the independent review rule.
            if t.state == State::Verified
                || (t.state == State::Unaffected
                    && prior
                        .as_ref()
                        .is_some_and(|v| v.task.state != State::Unaffected))
            {
                t.state = State::PendingVerification;
                t.outstanding = true;
                review_ready = true;
                if submitted_by.is_none() {
                    let submitter=self.tx.query_one("SELECT actor FROM argus_component WHERE ws=$1 AND snapshot=$2 AND component=$3",&[&self.ws,&t.inventory_ref,&t.component_key]).await?.get(0);
                    submitted_by = Some(submitter)
                }
                if let Some(ref old) = prior
                    && old.task.priority != "clear"
                {
                    t.priority = old.task.priority.clone()
                }
            } else {
                submitted_by = None;
            }
            changed.push(t.id.clone());
            self.store_task(&TeamTask {
                task: t,
                submitted_by,
                reviewed_by: None,
                review_ready,
                basis,
            })
            .await?;
        }
        Ok(changed)
    }
    async fn display_task(&self, t: &TeamTask) -> Result<Value> {
        let blocked = if let Some(ref submitter) = t.submitted_by {
            !self.tx.query_one("SELECT EXISTS(SELECT 1 FROM argus_member WHERE ws=$1 AND active AND role='reviewer' AND subject<>$2)",&[&self.ws,submitter]).await?.get::<_,bool>(0)
        } else {
            false
        };
        Ok(t.public(blocked))
    }
    async fn load_task(&self, id: &str) -> Result<TeamTask> {
        stored(
            self.tx
                .query_opt(
                    "SELECT body FROM argus_task WHERE ws=$1 AND id=$2",
                    &[&self.ws, &id],
                )
                .await?
                .ok_or_else(missing)?
                .get(0),
        )
    }
    pub async fn tasks(&self, page: Window) -> Result<Value> {
        let size = page.size()?;
        let mut items = vec![];
        for row in self.tx.query("SELECT body FROM argus_task WHERE ws=$1 AND ($2='' OR event=$2 OR body->>'state'=$2)
            ORDER BY (body->>'outstanding')::bool DESC,body->>'priority',id LIMIT $3 OFFSET $4",
            &[&self.ws,&page.q,&(size+1),&page.offset]).await?{
            let t=stored(row.get(0))?;
            items.push(self.display_task(&t).await?);
        }
        let more = items.len() > size as usize;
        items.truncate(size as usize);
        Ok(json!({"items":items,"more":more,"offset":page.offset}))
    }
    pub async fn task_detail(&self, id: &str) -> Result<Value> {
        let t = self.load_task(id).await?;
        let decisions:Vec<Value>=self.tx.query("SELECT body FROM argus_decision WHERE ws=$1 AND task=$2 ORDER BY version DESC LIMIT 200",&[&self.ws,&id]).await?
             .into_iter().map(|r|r.get(0)).collect();
        let evidence: Value = self
            .tx
            .query_one(
                "SELECT body FROM argus_component WHERE ws=$1 AND snapshot=$2 AND component=$3",
                &[&self.ws, &t.task.inventory_ref, &t.task.component_key],
            )
            .await?
            .get(0);
        Ok(json!({"task":self.display_task(&t).await?,"decisions":decisions,"inventory":evidence}))
    }
    pub async fn transition(&self, id: &str, request: &str, c: Change) -> Result<Value> {
        let mut item = self.load_task(id).await?;
        let approval = matches!(c.action.as_str(), "approve" | "reject" | "review");
        if approval && (self.role != "reviewer" || item.submitted_by.as_deref() == Some(self.actor))
        {
            return Err(denied());
        }
        if c.expected_version != item.task.row_version {
            return Err(conflict("version_conflict").detail(
                json!({"current":{"row_version":item.task.row_version,"state":item.task.state}}),
            ));
        }
        let action = match c.action.as_str() {
            "approve" | "reject" => Action::Reopen,
            "claim" => Action::Claim,
            "submit" => Action::Submit,
            "correct" => Action::Correct,
            "defer" => Action::Defer,
            "reopen" => Action::Reopen,
            "review" => Action::Review,
            _ => return Err(bad("illegal_transition")),
        };
        if c.until.is_some() && !matches!(action, Action::Defer | Action::Review)
            || c.selected_ref.is_some() && action != Action::Review
        {
            return Err(bad("illegal_transition"));
        }
        let at = now();
        let d = Decision {
            action,
            reason: c.reason,
            request_id: request.into(),
            actor: self.actor.into(),
            task_id: id.into(),
            owner: if matches!(action, Action::Claim | Action::Defer | Action::Submit) {
                self.actor.into()
            } else {
                String::new()
            },
            until: c.until,
            at,
            evidence_refs: c.evidence_refs,
            selected_ref: c.selected_ref,
            expected_version: c.expected_version,
        };
        if item.expired() {
            item.task.state = State::NeedsReview;
            item.task.outstanding = true
        }
        let mut state = transition(&item.task, &d).map_err(bad)?;
        if c.action == "approve" || c.action == "reject" {
            if item.task.state != State::PendingVerification || item.submitted_by.is_none() {
                return Err(conflict("review_required"));
            }
            if c.action == "approve" {
                if !item.review_ready || item.task.applicability != Applicability::Unaffected {
                    return Err(conflict("verification_evidence_required"));
                }
                if !d.evidence_refs.contains(&item.task.advisory_ref)
                    || !d.evidence_refs.contains(&item.task.inventory_ref)
                {
                    return Err(bad("invalid_evidence"));
                }
                state = State::Verified;
                item.task.priority = "clear".into();
            }
            item.reviewed_by = Some(self.actor.into());
        } else if action == Action::Review {
            // Manual source selection may reopen a case but cannot certify a fix.
            let batch = self.batch(&item.task.event_id, at).await?;
            let alt = replay(&batch, std::slice::from_ref(&d), &[], at)
                .tasks
                .into_iter()
                .find(|t| t.id == id && t.selected_ref == d.selected_ref)
                .ok_or_else(|| bad("invalid_evidence"))?;
            item.task.advisory_ref = alt.advisory_ref;
            item.task.selected_ref = alt.selected_ref;
            item.task.fixed = alt.fixed;
            item.task.applicability = alt.applicability;
            item.task.reasons = alt.reasons;
            item.task.priority = alt.priority;
            state = if alt.state.closed() {
                State::NeedsReview
            } else {
                alt.state
            };
            item.reviewed_by = Some(self.actor.into());
        } else {
            item.submitted_by = if action == Action::Submit {
                Some(self.actor.into())
            } else {
                None
            };
            item.reviewed_by = None;
            if action == Action::Correct {
                item.task.selected_ref = None;
                item.review_ready = false;
            }
        }
        if !d.owner.is_empty() {
            item.task.owner = d.owner.clone()
        }
        item.task.state = state;
        item.task.outstanding = !state.closed();
        item.task.row_version += 1;
        item.task.updated_at = at;
        item.task.until = d.until;
        let mut record = json!(d);
        record["action"] = json!(c.action);
        record["state"] = json!(state);
        self.store_task(&item).await?;
        self.tx.execute("INSERT INTO argus_decision(ws,task,version,actor,at,body) VALUES($1,$2,$3,$4,$5,$6)",
             &[&self.ws,&id,&(item.task.row_version as i64),&self.actor,&at,&record]).await?;
        self.advance().await?;
        Ok(json!({"task":self.display_task(&item).await?}))
    }
}
