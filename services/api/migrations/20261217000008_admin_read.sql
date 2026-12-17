-- M6: org administrators read (never write) the results of their organization's members.
--
-- The owner-only policies of M3–M5 stay as they are. One extra permissive FOR SELECT policy per
-- table admits rows of the current organization when the current user is an active org admin
-- there. The check reads org_memberships (SECURITY DEFINER, so the users/memberships RLS does
-- not hide the caller's own row) instead of trusting a role setting from the request. Audio
-- tables get no admin policy.

CREATE FUNCTION app_is_org_admin() RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public AS
$$
    SELECT EXISTS (
        SELECT 1 FROM org_memberships m
        WHERE m.user_id = nullif(current_setting('app.user_id', true), '')::uuid
          AND m.organization_id = nullif(current_setting('app.org_id', true), '')::uuid
          AND m.role = 'org_admin'
          AND m.disabled_at IS NULL
    )
$$;

REVOKE ALL ON FUNCTION app_is_org_admin() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION app_is_org_admin() TO app_runtime, app_platform;

DO $$
DECLARE t text;
BEGIN
    FOREACH t IN ARRAY ARRAY['pronunciation_attempts', 'exam_sessions', 'exam_answers',
                             'placement_tests', 'conversation_sessions', 'conversation_turns'] LOOP
        EXECUTE format(
            'CREATE POLICY %I ON %I FOR SELECT
               USING (organization_id = app_org_id() AND app_is_org_admin())',
            t || '_org_admin_read', t);
    END LOOP;
END
$$;

-- Activity per organization and day (dashboard, statistics).
CREATE INDEX pronunciation_attempts_org_time_idx ON pronunciation_attempts (organization_id, created_at);
CREATE INDEX exam_sessions_org_time_idx ON exam_sessions (organization_id, started_at);
CREATE INDEX conversation_sessions_org_time_idx ON conversation_sessions (organization_id, started_at);
