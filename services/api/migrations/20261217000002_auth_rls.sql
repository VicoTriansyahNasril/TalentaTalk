-- M1: runtime roles, row-level security, refresh-token rotation, audit log.
--
-- Roles (cluster-wide, created idempotently; login users are created outside migrations,
-- see infra/postgres/roles.sql):
--   app_runtime  : privileges used by every API request. Subject to RLS.
--   app_platform : the only identity RLS policies admit across organizations. The API
--                  switches to it with `SET LOCAL ROLE app_platform` for platform-admin
--                  work, always together with an audit_logs row (see src/db.rs).

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_runtime') THEN
        CREATE ROLE app_runtime NOLOGIN;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_platform') THEN
        CREATE ROLE app_platform NOLOGIN;
    END IF;
END
$$;

-- Refresh-token rotation metadata.
ALTER TABLE refresh_tokens
    ADD COLUMN replaced_by      uuid REFERENCES refresh_tokens (id) ON DELETE SET NULL,
    ADD COLUMN organization_id  uuid REFERENCES organizations (id) ON DELETE CASCADE,
    ADD COLUMN client           text NOT NULL DEFAULT 'mobile' CHECK (client IN ('mobile', 'web'));

-- Per-organization deactivation (a user may belong to several organizations).
ALTER TABLE org_memberships ADD COLUMN disabled_at timestamptz;
CREATE INDEX org_memberships_org_role_idx ON org_memberships (organization_id, role, user_id);

CREATE TABLE audit_logs (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    organization_id  uuid REFERENCES organizations (id) ON DELETE CASCADE,
    actor_user_id    uuid REFERENCES users (id) ON DELETE SET NULL,
    action           text NOT NULL,
    target_type      text NOT NULL,
    target_id        uuid,
    metadata         jsonb NOT NULL DEFAULT '{}'::jsonb,
    created_at       timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX audit_logs_org_idx ON audit_logs (organization_id, id DESC);

-- Privileges. Both roles get DML; RLS decides which rows.
GRANT USAGE ON SCHEMA public TO app_runtime, app_platform;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO app_runtime, app_platform;
REVOKE ALL ON _sqlx_migrations FROM app_runtime, app_platform;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
    GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO app_runtime, app_platform;

-- Helpers reading the per-transaction request context.
CREATE FUNCTION app_org_id() RETURNS uuid LANGUAGE sql STABLE AS
$$ SELECT nullif(current_setting('app.org_id', true), '')::uuid $$;
CREATE FUNCTION app_user_id() RETURNS uuid LANGUAGE sql STABLE AS
$$ SELECT nullif(current_setting('app.user_id', true), '')::uuid $$;
CREATE FUNCTION app_is_platform() RETURNS boolean LANGUAGE sql STABLE AS
$$ SELECT current_user = 'app_platform' $$;

-- Row-level security.
ALTER TABLE organizations ENABLE ROW LEVEL SECURITY;
CREATE POLICY organizations_access ON organizations
    USING (id = app_org_id() OR app_is_platform())
    WITH CHECK (app_is_platform());

ALTER TABLE org_memberships ENABLE ROW LEVEL SECURITY;
CREATE POLICY org_memberships_access ON org_memberships
    USING (organization_id = app_org_id() OR app_is_platform())
    WITH CHECK (organization_id = app_org_id() OR app_is_platform());

ALTER TABLE users ENABLE ROW LEVEL SECURITY;
CREATE POLICY users_read ON users FOR SELECT
    USING (
        id = app_user_id()
        OR app_is_platform()
        OR EXISTS (
            SELECT 1 FROM org_memberships m
            WHERE m.user_id = users.id AND m.organization_id = app_org_id()
        )
    );
-- New users are created inside an organization context (or by the platform); the
-- membership row that ties them to the organization is checked by its own policy.
CREATE POLICY users_insert ON users FOR INSERT
    WITH CHECK ((app_org_id() IS NOT NULL AND NOT is_platform_admin) OR app_is_platform());
CREATE POLICY users_update ON users FOR UPDATE
    USING (
        id = app_user_id()
        OR app_is_platform()
        OR EXISTS (
            SELECT 1 FROM org_memberships m
            WHERE m.user_id = users.id AND m.organization_id = app_org_id()
        )
    )
    WITH CHECK (app_is_platform() OR NOT is_platform_admin OR id = app_user_id());
CREATE POLICY users_delete ON users FOR DELETE USING (app_is_platform());

ALTER TABLE jobs ENABLE ROW LEVEL SECURITY;
CREATE POLICY jobs_access ON jobs
    USING (organization_id = app_org_id() OR app_is_platform())
    WITH CHECK (organization_id = app_org_id() OR app_is_platform());

ALTER TABLE audit_logs ENABLE ROW LEVEL SECURITY;
CREATE POLICY audit_logs_read ON audit_logs FOR SELECT
    USING (organization_id = app_org_id() OR app_is_platform());
CREATE POLICY audit_logs_insert ON audit_logs FOR INSERT
    WITH CHECK (
        organization_id = app_org_id()
        OR app_is_platform()
        -- self-service actions outside any organization (e.g. a platform admin's password)
        OR (organization_id IS NULL AND actor_user_id = app_user_id())
    );

-- refresh_tokens: no RLS. Tokens are only looked up by their SHA-256 hash or by the
-- authenticated user's id; the table never leaves the API.

-- Pre-authentication lookups (login, refresh) run before any organization context exists.
-- SECURITY DEFINER executes as the migration owner, which is not subject to RLS.
CREATE FUNCTION auth_find_user(p_email text)
RETURNS TABLE (id uuid, name text, email text, password_hash text, is_platform_admin boolean)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public AS
$$
    SELECT u.id, u.name, u.email, u.password_hash, u.is_platform_admin
    FROM users u
    WHERE lower(u.email) = lower(trim(p_email)) AND u.disabled_at IS NULL
$$;

CREATE FUNCTION auth_get_user(p_id uuid)
RETURNS TABLE (id uuid, name text, email text, is_platform_admin boolean)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public AS
$$
    SELECT u.id, u.name, u.email, u.is_platform_admin
    FROM users u
    WHERE u.id = p_id AND u.disabled_at IS NULL
$$;

CREATE FUNCTION auth_memberships(p_user uuid)
RETURNS TABLE (organization_id uuid, organization_name text, role org_role, disabled_at timestamptz)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public AS
$$
    SELECT m.organization_id, o.name, m.role, m.disabled_at
    FROM org_memberships m
    JOIN organizations o ON o.id = m.organization_id
    WHERE m.user_id = p_user
    ORDER BY m.created_at, m.organization_id
$$;

REVOKE ALL ON FUNCTION auth_find_user(text), auth_get_user(uuid), auth_memberships(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION auth_find_user(text), auth_get_user(uuid), auth_memberships(uuid)
    TO app_runtime, app_platform;
