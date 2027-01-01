-- One SQLite file per workspace. UTC instants in microseconds for ordering,
-- original RFC3339 offsets in the immutable payload.
CREATE TABLE setting(key TEXT PRIMARY KEY, body TEXT NOT NULL CHECK(json_valid(body))) STRICT;
CREATE TABLE receipt(id TEXT PRIMARY KEY, digest TEXT NOT NULL, body TEXT NOT NULL CHECK(json_valid(body)), at INTEGER NOT NULL) STRICT;
CREATE TABLE source(
  id TEXT PRIMARY KEY, config TEXT NOT NULL CHECK(json_valid(config)), cursor TEXT, etag TEXT, last_success INTEGER,
  next_due INTEGER, failures INTEGER NOT NULL DEFAULT 0, error TEXT, isolated INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE sync_run(
  id TEXT PRIMARY KEY, source TEXT NOT NULL, at INTEGER NOT NULL, result TEXT NOT NULL, cursor TEXT, added INTEGER NOT NULL,
  duplicates INTEGER NOT NULL, skipped INTEGER NOT NULL
) STRICT;
CREATE INDEX sync_times ON sync_run(source,at);
CREATE TABLE quarantine(run TEXT NOT NULL REFERENCES sync_run(id), row_no INTEGER NOT NULL, code TEXT NOT NULL, PRIMARY KEY(run,row_no)) STRICT;
CREATE TABLE revision(
  seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, event_id TEXT NOT NULL, document TEXT NOT NULL, source TEXT NOT NULL,
  external TEXT NOT NULL, observed INTEGER NOT NULL, published INTEGER, digest TEXT NOT NULL,
  raw_hash TEXT NOT NULL, body TEXT NOT NULL CHECK(json_valid(body)), UNIQUE(document,digest)
) STRICT;
CREATE INDEX revision_at ON revision(observed,id);
CREATE INDEX revision_doc ON revision(document,observed);
CREATE INDEX revision_event ON revision(event_id,observed);
CREATE TABLE observation(
  run TEXT NOT NULL REFERENCES sync_run(id), revision TEXT NOT NULL REFERENCES revision(id),
  ref TEXT NOT NULL, raw_hash TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(run,ref)
) STRICT;
CREATE TABLE event_link(
  seq INTEGER PRIMARY KEY, ref TEXT NOT NULL REFERENCES revision(id), original TEXT NOT NULL,
  target TEXT NOT NULL, at INTEGER NOT NULL, reason TEXT NOT NULL, request TEXT NOT NULL
) STRICT;
CREATE INDEX link_at ON event_link(ref,at);
CREATE TABLE snapshot(
  id TEXT PRIMARY KEY, observed INTEGER NOT NULL, collected INTEGER NOT NULL, coverage TEXT NOT NULL, format TEXT NOT NULL, digest TEXT NOT NULL
) STRICT;
CREATE TABLE component(
  seq INTEGER PRIMARY KEY, snapshot TEXT NOT NULL REFERENCES snapshot(id), component_key TEXT NOT NULL,
  product TEXT NOT NULL, package TEXT NOT NULL, observed INTEGER NOT NULL, collected INTEGER NOT NULL,
  body TEXT NOT NULL CHECK(json_valid(body)), UNIQUE(snapshot,component_key)
) STRICT;
CREATE INDEX component_lookup ON component(product,observed);
CREATE INDEX component_package ON component(package,observed);
CREATE INDEX component_recent ON component(component_key,collected DESC,observed DESC);
CREATE TABLE policy(seq INTEGER PRIMARY KEY, at INTEGER NOT NULL, body TEXT NOT NULL CHECK(json_valid(body))) STRICT;
CREATE TABLE decision(
  seq INTEGER PRIMARY KEY, request TEXT UNIQUE NOT NULL, task_id TEXT NOT NULL, event_id TEXT NOT NULL,
  at INTEGER NOT NULL, body TEXT NOT NULL CHECK(json_valid(body))
) STRICT;
CREATE INDEX decision_event ON decision(event_id,at);
CREATE TABLE note(
  id TEXT PRIMARY KEY, event_id TEXT NOT NULL, ref TEXT NOT NULL REFERENCES revision(id), at INTEGER NOT NULL,
  text TEXT NOT NULL, kind TEXT NOT NULL
) STRICT;
CREATE TABLE notification(
  key TEXT PRIMARY KEY, task_id TEXT NOT NULL, channel TEXT NOT NULL, at INTEGER NOT NULL, body TEXT NOT NULL,
  delivered INTEGER, muted_until INTEGER, attempts INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE audit(seq INTEGER PRIMARY KEY, at INTEGER NOT NULL, action TEXT NOT NULL, subject TEXT NOT NULL, result TEXT NOT NULL) STRICT;
CREATE TABLE job(
  id TEXT PRIMARY KEY, kind TEXT NOT NULL, subject TEXT NOT NULL, status TEXT NOT NULL, at INTEGER NOT NULL,
  attempt INTEGER NOT NULL DEFAULT 0, lease_until INTEGER, heartbeat INTEGER, next_run INTEGER, error TEXT,
  progress INTEGER NOT NULL DEFAULT 0, cancelled INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX queue ON job(status,next_run,lease_until);
CREATE TABLE report(
  id TEXT PRIMARY KEY, period_key TEXT NOT NULL, revision INTEGER NOT NULL, at INTEGER NOT NULL, cutoff INTEGER NOT NULL,
  digest TEXT NOT NULL, body TEXT NOT NULL, UNIQUE(period_key,revision), UNIQUE(period_key,digest)
) STRICT;
CREATE TABLE artifact(
  id TEXT PRIMARY KEY, object TEXT NOT NULL, kind TEXT NOT NULL, digest TEXT, at INTEGER NOT NULL, result TEXT NOT NULL
) STRICT;
CREATE TABLE model_run(
  id TEXT PRIMARY KEY, event_id TEXT NOT NULL, cache_key TEXT NOT NULL, model TEXT NOT NULL, at INTEGER NOT NULL,
  status TEXT NOT NULL, body TEXT, refs TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX valid_analysis ON model_run(cache_key) WHERE status='accepted';
CREATE TABLE budget_entry(
  request TEXT PRIMARY KEY, day TEXT NOT NULL, period TEXT NOT NULL, amount INTEGER NOT NULL CHECK(amount>=0),
  settled INTEGER, status TEXT NOT NULL, price TEXT NOT NULL, usage TEXT, at INTEGER NOT NULL
) STRICT;
CREATE INDEX costs ON budget_entry(period,day);
-- The following projections can be rebuilt without dispatching notifications.
CREATE TABLE event_view(id TEXT PRIMARY KEY, latest INTEGER NOT NULL, current TEXT NOT NULL REFERENCES revision(id),
  body TEXT NOT NULL CHECK(json_valid(body))) STRICT;
CREATE INDEX event_latest ON event_view(latest DESC,id);
CREATE TABLE event_ref(ref TEXT PRIMARY KEY REFERENCES revision(id), event_id TEXT NOT NULL) STRICT;
CREATE INDEX event_members ON event_ref(event_id);
CREATE TABLE affected_product(product TEXT NOT NULL,event_id TEXT NOT NULL,PRIMARY KEY(product,event_id)) STRICT;
CREATE INDEX affected_event ON affected_product(event_id);
CREATE VIRTUAL TABLE search USING fts5(ref UNINDEXED,content,tokenize='trigram');
CREATE TABLE task(id TEXT PRIMARY KEY,event_id TEXT NOT NULL, priority INTEGER NOT NULL, at INTEGER NOT NULL, body TEXT NOT NULL) STRICT;
CREATE INDEX task_event ON task(event_id,priority);
CREATE TABLE assessment(
  task_id TEXT NOT NULL, version INTEGER NOT NULL, event_id TEXT NOT NULL, at INTEGER NOT NULL, body TEXT NOT NULL, PRIMARY KEY(task_id,version)
) STRICT;
CREATE INDEX assessment_event ON assessment(event_id,at);
CREATE TABLE edge(
  id TEXT PRIMARY KEY, event_id TEXT NOT NULL, src TEXT NOT NULL, dst TEXT NOT NULL, ref TEXT NOT NULL,
  observed INTEGER NOT NULL, body TEXT NOT NULL CHECK(json_valid(body))
) STRICT;
CREATE INDEX edge_event ON edge(event_id,observed);
CREATE INDEX edge_src ON edge(src,observed);
CREATE INDEX edge_dst ON edge(dst,observed);
PRAGMA user_version=1;
