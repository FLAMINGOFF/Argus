-- A global owner identifies a current inventory observation or archived report.
ALTER TABLE edge ADD COLUMN owner TEXT NOT NULL DEFAULT '';
CREATE INDEX edge_owner ON edge(owner);
CREATE INDEX edge_by_from ON edge(src,id);
CREATE INDEX edge_by_to ON edge(dst,id);
CREATE INDEX original_target ON event_link(target,at);
CREATE INDEX observed_ref ON observation(ref,at);
CREATE INDEX revision_source ON revision(source,observed);
PRAGMA user_version=3;
