-- Optional fields allow prior analysis records to retain their original identity.
ALTER TABLE model_run ADD COLUMN pairing TEXT;
ALTER TABLE model_run ADD COLUMN purpose TEXT;
ALTER TABLE model_run ADD COLUMN disputed TEXT CHECK (disputed IS NULL OR json_valid(disputed));
CREATE INDEX model_scope ON model_run(event_id,at DESC);
CREATE INDEX link_request ON event_link(request,seq);
CREATE INDEX link_original ON event_link(original,at);
CREATE INDEX event_title ON event_view(lower(json_extract(body,'$.title')));
CREATE INDEX event_product ON event_view(lower(json_extract(body,'$.product')));
CREATE INDEX revision_parent ON revision(json_extract(body,'$.cites'));
CREATE TABLE evidence_claim(
  id TEXT PRIMARY KEY, revision TEXT NOT NULL REFERENCES revision(id), origin TEXT NOT NULL,
  locator TEXT NOT NULL, quote_hash TEXT NOT NULL, kind TEXT NOT NULL
) STRICT;
CREATE INDEX claim_read ON evidence_claim(revision);
PRAGMA user_version=4;
