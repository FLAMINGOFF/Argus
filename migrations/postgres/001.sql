-- All workspace-owned identifiers are composite, including cross-references.
CREATE TABLE argus_meta (
  schema_version integer PRIMARY KEY,
  checksum text NOT NULL, applied_at timestamptz NOT NULL DEFAULT now(),
  issuer text NOT NULL, client_id text NOT NULL
);
CREATE TABLE argus_workspace (
  id uuid PRIMARY KEY, name text NOT NULL, generation bigint NOT NULL DEFAULT 0,
  daily bigint NOT NULL DEFAULT 0, monthly bigint NOT NULL DEFAULT 0,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE argus_member (
  ws uuid NOT NULL REFERENCES argus_workspace(id), subject text NOT NULL,
  role text NOT NULL CHECK (role IN ('reader','analyst','reviewer')),
  admin boolean NOT NULL, can_export boolean NOT NULL, active boolean NOT NULL,
  changed_at timestamptz NOT NULL DEFAULT now(), reauth_after timestamptz NOT NULL DEFAULT 'epoch',
  PRIMARY KEY (ws,subject), CHECK(role<>'reader' OR admin OR NOT can_export)
);
CREATE INDEX argus_member_login ON argus_member(subject,ws) WHERE active;
CREATE TABLE argus_challenge (
  id uuid PRIMARY KEY, request text UNIQUE NOT NULL,
  nonce text NOT NULL, state text NOT NULL, pkce text NOT NULL, callback text NOT NULL,
  expires_at timestamptz NOT NULL
);
CREATE TABLE argus_session (
  digest text PRIMARY KEY, subject text NOT NULL,
  issued_at timestamptz NOT NULL DEFAULT now(), expires_at timestamptz NOT NULL,
  revoked boolean NOT NULL DEFAULT false
);
CREATE INDEX argus_session_expiry ON argus_session(expires_at);
CREATE TABLE argus_audit (
  id uuid PRIMARY KEY, at timestamptz NOT NULL DEFAULT clock_timestamp(),
  ws uuid, actor text NOT NULL, operation text NOT NULL,
  object text NOT NULL, result text NOT NULL
);
CREATE INDEX argus_audit_scope ON argus_audit(ws,at DESC,id);
CREATE FUNCTION argus_immutable() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'append-only Argus log';
END;
$$;
CREATE TRIGGER argus_audit_immutable BEFORE UPDATE OR DELETE OR TRUNCATE ON argus_audit
FOR EACH STATEMENT EXECUTE FUNCTION argus_immutable();

CREATE TABLE argus_receipt (
  ws uuid NOT NULL, subject text NOT NULL, request text NOT NULL,
  digest text NOT NULL, body jsonb NOT NULL, at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY(ws,subject,request), FOREIGN KEY(ws,subject) REFERENCES argus_member(ws,subject)
);
CREATE TABLE argus_preview (
  ws uuid NOT NULL, subject text NOT NULL, id uuid NOT NULL,
  digest text NOT NULL, batch jsonb NOT NULL, summary jsonb NOT NULL, expires_at timestamptz NOT NULL,
  PRIMARY KEY(ws,subject,id), FOREIGN KEY(ws,subject) REFERENCES argus_member(ws,subject)
);
CREATE TABLE argus_revision (
  ws uuid NOT NULL REFERENCES argus_workspace(id), id text NOT NULL, event text NOT NULL,
  document text NOT NULL, digest text NOT NULL, observed timestamptz NOT NULL,
  published timestamptz NOT NULL, source text NOT NULL, product text NOT NULL,
  search_text text NOT NULL, products text[] NOT NULL, body jsonb NOT NULL, actor text NOT NULL,
  PRIMARY KEY(ws,id), UNIQUE(ws,document,digest), FOREIGN KEY(ws,actor) REFERENCES argus_member(ws,subject)
);
CREATE INDEX argus_revision_products ON argus_revision USING gin(products);
CREATE INDEX argus_event_lookup ON argus_revision(ws,event,observed DESC,id);
CREATE INDEX argus_revision_order ON argus_revision(ws,observed DESC,event);
CREATE TABLE argus_component (
  ws uuid NOT NULL REFERENCES argus_workspace(id), snapshot text NOT NULL,
  component text NOT NULL, product text NOT NULL, bare text NOT NULL, observed timestamptz NOT NULL, body jsonb NOT NULL,
  actor text NOT NULL, PRIMARY KEY(ws,snapshot,component),
  FOREIGN KEY(ws,actor) REFERENCES argus_member(ws,subject)
);
CREATE INDEX argus_bare_product ON argus_component(ws,bare);
CREATE INDEX argus_product_lookup ON argus_component(ws,product,observed);
CREATE TABLE argus_task (
  ws uuid NOT NULL, id text NOT NULL, event text NOT NULL,
  revision text NOT NULL, snapshot text NOT NULL, component text NOT NULL,
  version bigint NOT NULL, body jsonb NOT NULL,
  PRIMARY KEY(ws,id), FOREIGN KEY(ws,revision) REFERENCES argus_revision(ws,id),
  FOREIGN KEY(ws,snapshot,component) REFERENCES argus_component(ws,snapshot,component)
);
CREATE INDEX argus_task_event ON argus_task(ws,event,id);
CREATE TABLE argus_decision (
  ws uuid NOT NULL, task text NOT NULL, version bigint NOT NULL,
  actor text NOT NULL, at timestamptz NOT NULL, body jsonb NOT NULL,
  PRIMARY KEY(ws,task,version), FOREIGN KEY(ws,task) REFERENCES argus_task(ws,id),
  FOREIGN KEY(ws,actor) REFERENCES argus_member(ws,subject)
);
CREATE TABLE argus_note (
  ws uuid NOT NULL, reference text NOT NULL, id uuid NOT NULL, actor text NOT NULL,
  at timestamptz NOT NULL DEFAULT now(), body text NOT NULL,
  PRIMARY KEY(ws,id), FOREIGN KEY(ws,reference) REFERENCES argus_revision(ws,id),
  FOREIGN KEY(ws,actor) REFERENCES argus_member(ws,subject)
);
CREATE TABLE argus_report (
  ws uuid NOT NULL REFERENCES argus_workspace(id), id text NOT NULL, series text NOT NULL,
  generation bigint NOT NULL, revision integer NOT NULL, at timestamptz NOT NULL DEFAULT now(),
  body jsonb NOT NULL, PRIMARY KEY(ws,id), UNIQUE(ws,series,revision)
);
CREATE TABLE argus_report_ref (
  ws uuid NOT NULL, report text NOT NULL, reference text NOT NULL,
  PRIMARY KEY(ws,report,reference), FOREIGN KEY(ws,report) REFERENCES argus_report(ws,id),
  FOREIGN KEY(ws,reference) REFERENCES argus_revision(ws,id)
);
CREATE TABLE argus_source (
  ws uuid NOT NULL REFERENCES argus_workspace(id), id text NOT NULL, enabled boolean NOT NULL,
  cursor_value text, etag text, last_success timestamptz, error text,
  PRIMARY KEY(ws,id)
);
CREATE TABLE argus_job (
  ws uuid NOT NULL, id uuid NOT NULL, source text NOT NULL, actor text NOT NULL,
  session_digest text NOT NULL, status text NOT NULL, attempt integer NOT NULL DEFAULT 0,
  created_at timestamptz NOT NULL DEFAULT now(), heartbeat timestamptz, lease uuid,
  lease_until timestamptz, next_run timestamptz NOT NULL DEFAULT now(),
  progress integer NOT NULL DEFAULT 0, error text, result jsonb,
  PRIMARY KEY(ws,id), FOREIGN KEY(ws,source) REFERENCES argus_source(ws,id),
  FOREIGN KEY(ws,actor) REFERENCES argus_member(ws,subject),
  CHECK(status IN ('queued','running','retry','failed','cancelled','done'))
);
CREATE UNIQUE INDEX argus_running ON argus_job(ws,source) WHERE status IN ('queued','running','retry');
CREATE INDEX argus_queue ON argus_job(next_run) WHERE status IN ('queued','running','retry');
CREATE TRIGGER argus_decision_immutable BEFORE UPDATE OR DELETE OR TRUNCATE ON argus_decision
FOR EACH STATEMENT EXECUTE FUNCTION argus_immutable();
CREATE TRIGGER argus_revision_immutable BEFORE UPDATE OR DELETE OR TRUNCATE ON argus_revision
FOR EACH STATEMENT EXECUTE FUNCTION argus_immutable();
CREATE TRIGGER argus_component_immutable BEFORE UPDATE OR DELETE OR TRUNCATE ON argus_component
FOR EACH STATEMENT EXECUTE FUNCTION argus_immutable();
