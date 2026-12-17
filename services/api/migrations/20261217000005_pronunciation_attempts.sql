-- M3: pronunciation attempts, their audio, and job claiming for the scoring runner.
--
-- An attempt belongs to exactly one user in one organization. RLS admits only that user
-- (organization_id = app.org_id AND user_id = app.user_id); admin read access arrives later as an
-- additional permissive policy. The attempt keeps a snapshot of the target text/IPA so history
-- survives edits and deletes of the material (item_id is SET NULL).

CREATE TABLE pronunciation_attempts (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    organization_id  uuid NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    user_id          uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    item_id          uuid REFERENCES pronunciation_items (id) ON DELETE SET NULL,
    kind             text NOT NULL CHECK (kind IN ('phoneme', 'word', 'sentence')),
    target_text      text NOT NULL,
    target_ipa       text NOT NULL,
    status           text NOT NULL DEFAULT 'queued'
                     CHECK (status IN ('queued', 'processing', 'done', 'failed')),
    score            real CHECK (score BETWEEN 0 AND 100),
    spoken_ipa       text,
    -- [{expected, spoken, status: correct|substituted|missing|extra}]
    phonemes         jsonb,
    model_version    text,
    error_code       text CHECK (error_code IN ('audio_invalid', 'ai_unavailable', 'scoring_failed')),
    duration_ms      int NOT NULL CHECK (duration_ms > 0),
    created_at       timestamptz NOT NULL DEFAULT now(),
    scored_at        timestamptz,
    updated_at       timestamptz NOT NULL DEFAULT now(),
    CHECK ((status = 'failed') = (error_code IS NOT NULL)),
    CHECK (status <> 'done' OR (score IS NOT NULL AND phonemes IS NOT NULL))
);
CREATE INDEX pronunciation_attempts_user_idx
    ON pronunciation_attempts (organization_id, user_id, id DESC);
CREATE INDEX pronunciation_attempts_item_idx
    ON pronunciation_attempts (user_id, item_id, id DESC);
CREATE INDEX pronunciation_attempts_item_fk_idx ON pronunciation_attempts (item_id);

-- Audio bytes live apart from the attempt row so history listings stay small. (M3 keeps clips
-- in Postgres; object storage is an M7 hardening step behind the API's audio_store module.)
CREATE TABLE pronunciation_audio (
    attempt_id       uuid PRIMARY KEY REFERENCES pronunciation_attempts (id) ON DELETE CASCADE,
    organization_id  uuid NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    user_id          uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    mime_type        text NOT NULL,
    data             bytea NOT NULL,
    created_at       timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX pronunciation_audio_owner_idx ON pronunciation_audio (organization_id, user_id);

ALTER TABLE pronunciation_attempts ENABLE ROW LEVEL SECURITY;
CREATE POLICY pronunciation_attempts_own ON pronunciation_attempts
    USING (organization_id = app_org_id() AND user_id = app_user_id())
    WITH CHECK (organization_id = app_org_id() AND user_id = app_user_id());

ALTER TABLE pronunciation_audio ENABLE ROW LEVEL SECURITY;
CREATE POLICY pronunciation_audio_own ON pronunciation_audio
    USING (organization_id = app_org_id() AND user_id = app_user_id())
    WITH CHECK (organization_id = app_org_id() AND user_id = app_user_id());

-- Job leases: a running job whose lease expired (crashed runner) is claimed again.
ALTER TABLE jobs ADD COLUMN locked_until timestamptz;
CREATE INDEX jobs_lease_idx ON jobs (locked_until) WHERE status = 'running';
CREATE INDEX jobs_org_idx ON jobs (organization_id);

-- The job runner is a system actor working across organizations. Claiming goes through this
-- SECURITY DEFINER function (owner, not subject to RLS); everything the runner then reads or
-- writes happens in an RLS-scoped transaction for the job's organization and user.
CREATE FUNCTION claim_jobs(p_limit int, p_lease_seconds int)
RETURNS TABLE (id uuid, organization_id uuid, kind text, payload jsonb, attempts int,
               max_attempts int, created_at timestamptz)
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path = public AS
$$
    UPDATE jobs j
    SET status = 'running',
        attempts = j.attempts + 1,
        locked_until = now() + make_interval(secs => p_lease_seconds),
        updated_at = now()
    FROM (
        SELECT c.id FROM jobs c
        WHERE (c.status = 'queued' AND c.run_after <= now())
           OR (c.status = 'running' AND c.locked_until < now())
        ORDER BY c.run_after, c.id
        LIMIT greatest(p_limit, 0)
        FOR UPDATE SKIP LOCKED
    ) picked
    WHERE j.id = picked.id
    RETURNING j.id, j.organization_id, j.kind, j.payload, j.attempts, j.max_attempts, j.created_at
$$;

REVOKE ALL ON FUNCTION claim_jobs(int, int) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION claim_jobs(int, int) TO app_runtime;
