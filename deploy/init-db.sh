#!/bin/sh
# Called once by the PostgreSQL entrypoint in a new volume.
set -eu
ARGUS_SECRET="$(cat /run/secrets/pg_app)"
test -n "$ARGUS_SECRET"
export ARGUS_SECRET
psql --no-psqlrc --set ON_ERROR_STOP=on --username "$POSTGRES_USER" --dbname postgres <<'SQL'
\getenv app_secret ARGUS_SECRET
CREATE ROLE argus LOGIN PASSWORD :'app_secret' NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION;
CREATE DATABASE argus OWNER argus;
REVOKE ALL ON DATABASE argus FROM PUBLIC;
\connect argus
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
SQL
unset ARGUS_SECRET
