-- Owners distinguish active desktop sessions. Attempts fence responses from
-- an earlier retry of the same job, including late failures.
ALTER TABLE job ADD COLUMN lease_owner TEXT;
CREATE INDEX sync_lease ON job(lease_owner,status,lease_until);
CREATE INDEX sync_by_source ON job(subject,status);
PRAGMA user_version=8;
