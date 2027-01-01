CREATE TABLE use_control(
 ref TEXT PRIMARY KEY REFERENCES revision(id), block_ai INTEGER NOT NULL, block_copy INTEGER NOT NULL,
 at INTEGER NOT NULL
) STRICT;
ALTER TABLE artifact ADD COLUMN request_hash TEXT;
ALTER TABLE artifact ADD COLUMN bytes INTEGER;
CREATE TABLE archive_entry (
 folder_key TEXT NOT NULL, digest TEXT NOT NULL, stem TEXT NOT NULL,
 pdf_hash TEXT NOT NULL, json_hash TEXT NOT NULL, manifest TEXT NOT NULL, at INTEGER NOT NULL,
 PRIMARY KEY(folder_key,digest)
) STRICT;
PRAGMA user_version=6;
