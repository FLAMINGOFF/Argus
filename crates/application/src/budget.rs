//! Conservative accounting in integer micro-USD. A reservation and its eventual
//! settlement share a primary key. Ambiguous outcomes charge the full hold.
use crate::*;
use chrono::{Datelike, NaiveDate};
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Price {
    pub model: String,
    pub source: String,
    pub effective: NaiveDate,
    pub tier: String,
    pub context_limit: u64,
    pub input: u64,
    pub cached_input: u64,
    pub output: u64,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Caps {
    pub period: u64,
    pub day: u64,
    pub request: u64,
}
impl Default for Caps {
    fn default() -> Self {
        Self {
            period: 20_000_000,
            day: 2_000_000,
            request: 250_000,
        }
    }
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Usage {
    pub input: u64,
    pub cached_input: u64,
    pub output: u64,
}
impl Price {
    pub fn cost(&self, u: Usage) -> Result<u64> {
        let regular = u
            .input
            .checked_sub(u.cached_input)
            .ok_or_else(|| err("invalid_usage"))?;
        let mut cost = 0u128;
        for (tokens, rate) in [
            (regular, self.input),
            (u.cached_input, self.cached_input),
            (u.output, self.output),
        ] {
            cost = cost
                .checked_add(u128::from(tokens) * u128::from(rate))
                .ok_or_else(|| err("invalid_usage"))?;
        }
        u64::try_from(cost.div_ceil(1_000_000)).map_err(|_| err("invalid_usage"))
    }
    pub fn validate(&self, model: &str, now: Time) -> Result<()> {
        if self.input == 0
            || self.output == 0
            || self.cached_input > self.input
            || self.model != model
            || self.tier != "standard"
            || !self.source.starts_with("https://")
            || self.effective > now.date_naive()
            || self.context_limit == 0
        {
            return Err(err("price_unknown"));
        }
        Ok(())
    }
}
fn calendar(now: Time, p: &Preferences) -> Result<(String, String)> {
    let local = now.with_timezone(
        &p.timezone
            .parse::<chrono_tz::Tz>()
            .map_err(|_| err("invalid_time"))?,
    );
    Ok((
        local.date_naive().to_string(),
        format!("{}-{:02}", local.year(), local.month()),
    ))
}
fn balance(db: &Connection, now: Time) -> Result<(u64, u64, u64)> {
    let (day, month) = calendar(now, &setting(db, "preferences")?)?;
    // Holds with no final cost still consume capacity after a calendar
    // boundary. Once reconciled the cost belongs to the original request.
    Ok(db.query_row(
        "SELECT coalesce(sum(CASE WHEN day=?1 OR settled IS NULL
                                  THEN coalesce(settled,amount) ELSE 0 END),0),
                coalesce(sum(coalesce(settled,amount)),0),
                coalesce(sum(CASE WHEN settled IS NULL THEN amount ELSE 0 END),0)
           FROM budget_entry WHERE period=?2 OR settled IS NULL",
        params![day, month],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?)
}
pub(crate) fn hold(
    db: &Connection,
    id: &str,
    amount: u64,
    caps: Caps,
    price: &Price,
    now: Time,
) -> Result<()> {
    let (daily, period, _) = balance(db, now)?;
    if amount == 0
        || amount > caps.request
        || amount > caps.day.saturating_sub(daily)
        || amount > caps.period.saturating_sub(period)
    {
        return Err(err("budget_exceeded"));
    }
    let (day, month) = calendar(now, &setting(db, "preferences")?)?;
    db.execute("INSERT INTO budget_entry(request,day,period,amount,status,price,at) VALUES(?,?,?,?,'reserved',?,?)",
        params![id,day,month,amount,encode(price)?,now.timestamp_micros()])?;
    Ok(())
}
pub(crate) fn settle(
    db: &Connection,
    id: &str,
    amount: Option<u64>,
    status: &str,
    usage: Option<Usage>,
) -> Result<()> {
    let changed=db.execute("UPDATE budget_entry SET settled=?,status=?,usage=? WHERE request=? AND settled IS NULL AND status IN ('reserved','reconcile')",
        params![amount,status,usage.map(|u|encode(&u)).transpose()?,id])?;
    if changed != 1 {
        return Err(err("already_settled"));
    }
    Ok(())
}
impl Store {
    pub fn budget(&self, now: Time) -> Result<Value> {
        let (daily, period, pending) = balance(&self.db, now)?;
        let entries: Vec<Value> = rows(
            &self.db,
            "SELECT json_object('id',request,'at',at,'amount',amount,'settled',settled,'status',status,'model',json_extract(price,'$.model'),'usage',json(usage),'price',json(price)) FROM budget_entry ORDER BY settled IS NULL DESC, at DESC, request LIMIT 100",
            [],
        )?;
        let halted: Option<String> = setting(&self.db, "cloud_halted")?;
        Ok(json!({"day":daily,"period":period,"pending":pending,"entries":entries,"halted":halted}))
    }
    pub fn reconcile(&mut self, rid: &str, id: &str, amount: u64, now: Time) -> Result<Value> {
        once(
            &mut self.db,
            rid,
            &digest("reconcile", &(id, amount))?,
            now,
            |tx| {
                if !tx.prepare("SELECT 1 FROM budget_entry WHERE request=? AND (status='reconcile' OR (status='reserved' AND at<?))")?.exists(params![id,now.timestamp_micros()-600_000_000])?{return Err(err("not_pending"))}
                settle(tx, id, Some(amount), "manual", None)?;
                tx.execute("UPDATE model_run SET status='reconciled' WHERE id=? AND status IN ('running','outcome_unknown')", [id])?;
                audit(tx, now, "reconcile", id, "manual")?;
                Ok(json!({"id":id,"amount":amount}))
            },
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};
    fn price() -> Price {
        Price {
            model: "example".into(),
            tier: "standard".into(),
            context_limit: 128000,
            input: 8_000_000,
            cached_input: 4_000_000,
            output: 40_000_000,
            source: "https://example.invalid".into(),
            effective: "2026-01-01".parse().unwrap(),
        }
    }
    #[test]
    fn quote_and_cached_categories() {
        let mut p = price();
        let cost = p
            .cost(Usage {
                input: 6000,
                cached_input: 0,
                output: 1000,
            })
            .unwrap();
        assert_eq!(cost, 88_000);
        assert_eq!(cost * 300, 26_400_000);
        assert_eq!(
            p.cost(Usage {
                input: 6000,
                cached_input: 2000,
                output: 1000
            })
            .unwrap(),
            80_000
        );
        assert!(
            p.cost(Usage {
                input: 90,
                cached_input: 100,
                output: 0
            })
            .is_err()
        );
        p.input = 1;
        assert_eq!(
            p.cost(Usage {
                input: 1,
                cached_input: 0,
                output: 0
            })
            .unwrap(),
            1
        );
    }
    #[test]
    fn unsettled_costs_stay_visible_across_the_melbourne_month_boundary() {
        let mut store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let before = "2026-12-31T23:59:59+11:00".parse().unwrap();
        let after = "2027-01-01T00:00:00+11:00".parse().unwrap();
        hold(&store.db, "prior", 88000, Caps::default(), &price(), before).unwrap();
        settle(&store.db, "prior", None, "reconcile", None).unwrap();
        assert_eq!(balance(&store.db, after).unwrap(), (88000, 88000, 88000));
        assert_eq!(
            hold(
                &store.db,
                "extra",
                40000,
                Caps {
                    day: 120000,
                    ..Default::default()
                },
                &price(),
                after
            )
            .unwrap_err()
            .code,
            "budget_exceeded"
        );
        for i in 0..101 {
            let id = format!("new{i}");
            hold(&store.db, &id, 5, Caps::default(), &price(), after).unwrap();
            settle(&store.db, &id, Some(1), "settled", None).unwrap();
        }
        let b = store.budget(after).unwrap();
        assert_eq!(b["entries"][0]["id"], "prior");
        store.reconcile("manual", "prior", 55000, after).unwrap();
        assert_eq!(balance(&store.db, after).unwrap(), (101, 101, 0));
        assert_eq!(balance(&store.db, before).unwrap(), (55000, 55000, 0));
    }
    #[test]
    fn monthly_limit_stops_300_requests_before_exhaustion() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let first: Time = "2026-09-01T10:00:00+10:00".parse().unwrap();
        for i in 0..300 {
            let now = first + chrono::Duration::days(i / 10);
            let id = format!("n{i}");
            let r = hold(&store.db, &id, 88000, Caps::default(), &price(), now);
            if i < 227 {
                r.unwrap();
                settle(&store.db, &id, Some(88000), "settled", None).unwrap();
            } else {
                assert_eq!(r.unwrap_err().code, "budget_exceeded");
            }
        }
        assert_eq!(balance(&store.db, first).unwrap(), (880000, 19976000, 0));
    }
    #[test]
    fn two_connections_one_reservation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let store = Store::open(&path).unwrap();
        let now = "2026-09-02T15:00:00Z".parse().unwrap();
        let barrier = Arc::new(Barrier::new(2));
        let handles: Vec<_> = (0..2)
            .map(|i| {
                let barrier = barrier.clone();
                let path = path.clone();
                std::thread::spawn(move || -> Result<String> {
                    let mut s = Store::open(&path)?;
                    let id = format!("reservation-{i}");
                    barrier.wait();
                    let tx =
                        s.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                    hold(
                        &tx,
                        &id,
                        88000,
                        Caps {
                            day: 88000,
                            ..Default::default()
                        },
                        &price(),
                        now,
                    )?;
                    tx.commit()?;
                    Ok(id)
                })
            })
            .collect();
        let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert_eq!(
            results.iter().find_map(|r| r.as_ref().err()).unwrap().code,
            "budget_exceeded"
        );
        let id = results.into_iter().find_map(|r| r.ok()).unwrap();
        settle(&store.db, &id, Some(54000), "settled", None).unwrap();
        assert!(settle(&store.db, &id, Some(1), "settled", None).is_err());
        assert_eq!(balance(&store.db, now).unwrap(), (54000, 54000, 0));
    }
}
