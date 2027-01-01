-- Identifiers can be ambiguous across editions. Keep all candidate records.
CREATE TABLE study_identifier(
  identifier TEXT NOT NULL, ref TEXT NOT NULL REFERENCES revision(id),
  PRIMARY KEY(identifier,ref)
) STRICT;
CREATE INDEX study_ref ON study_identifier(ref);
CREATE INDEX revision_kind ON revision(json_extract(body,'$.kind'),observed);
CREATE INDEX event_notes ON note(event_id,at DESC);
CREATE INDEX artifact_ledger ON artifact(object,kind,at DESC);
PRAGMA user_version=5;
