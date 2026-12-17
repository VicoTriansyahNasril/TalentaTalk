-- Runtime login role for the API. Idempotent; run as a superuser/owner with
--   psql -v app_password=<secret> -f roles.sql
-- Called by init/10-roles.sh on first start and by `just db-roles` on existing volumes.
-- The API connects as talentatalk_app (no BYPASSRLS, owns nothing). It inherits app_runtime's
-- privileges and may only *switch* to app_platform explicitly (INHERIT FALSE, SET TRUE).
\set ON_ERROR_STOP on

SELECT 'CREATE ROLE app_runtime NOLOGIN'
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_runtime') \gexec
SELECT 'CREATE ROLE app_platform NOLOGIN'
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_platform') \gexec

SELECT format('CREATE ROLE talentatalk_app LOGIN NOSUPERUSER NOBYPASSRLS NOCREATEDB NOCREATEROLE PASSWORD %L', :'app_password')
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'talentatalk_app') \gexec
SELECT format('ALTER ROLE talentatalk_app WITH LOGIN NOSUPERUSER NOBYPASSRLS PASSWORD %L', :'app_password') \gexec

GRANT app_runtime TO talentatalk_app WITH INHERIT TRUE;
GRANT app_platform TO talentatalk_app WITH INHERIT FALSE, SET TRUE;
