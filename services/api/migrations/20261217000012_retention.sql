-- M7 retention. The sweeper is a system actor across organizations (like `claim_jobs`), so it
-- works through these SECURITY DEFINER functions; it never reads recording contents.

-- Finished jobs: `done` before p_done_before, `failed`/`dead` before p_failed_before.
CREATE FUNCTION purge_jobs(p_done_before timestamptz, p_failed_before timestamptz)
RETURNS bigint
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path = public AS
$$
    WITH gone AS (
        DELETE FROM jobs
        WHERE (status = 'done' AND updated_at < p_done_before)
           OR (status IN ('failed', 'dead') AND updated_at < p_failed_before)
        RETURNING 1
    )
    SELECT count(*) FROM gone
$$;

-- Recordings stored before p_before whose attempt/turn is finished (never one that a job still
-- needs). Deletes up to p_limit index rows per table and returns their object keys (NULL for
-- pre-M7 rows kept inline), so the caller deletes the objects before committing.
CREATE FUNCTION purge_audio(p_before timestamptz, p_limit int)
RETURNS TABLE (object_key text)
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path = public AS
$$
    WITH pron AS (
        DELETE FROM pronunciation_audio a
        WHERE a.attempt_id IN (
            SELECT x.attempt_id FROM pronunciation_audio x
            JOIN pronunciation_attempts t ON t.id = x.attempt_id
            WHERE x.created_at < p_before AND t.status IN ('done', 'failed')
            ORDER BY x.created_at
            LIMIT greatest(p_limit, 0)
        )
        RETURNING a.object_key
    ), conv AS (
        DELETE FROM conversation_audio a
        WHERE a.turn_id IN (
            SELECT x.turn_id FROM conversation_audio x
            JOIN conversation_turns t ON t.id = x.turn_id
            WHERE x.created_at < p_before AND t.status IN ('done', 'failed')
            ORDER BY x.created_at
            LIMIT greatest(p_limit, 0)
        )
        RETURNING a.object_key
    )
    SELECT object_key FROM pron
    UNION ALL
    SELECT object_key FROM conv
$$;

CREATE INDEX pronunciation_audio_created_idx ON pronunciation_audio (created_at);
CREATE INDEX conversation_audio_created_idx ON conversation_audio (created_at);
CREATE INDEX jobs_finished_idx ON jobs (updated_at) WHERE status IN ('done', 'failed', 'dead');

REVOKE ALL ON FUNCTION purge_jobs(timestamptz, timestamptz) FROM PUBLIC;
REVOKE ALL ON FUNCTION purge_audio(timestamptz, int) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION purge_jobs(timestamptz, timestamptz) TO app_runtime;
GRANT EXECUTE ON FUNCTION purge_audio(timestamptz, int) TO app_runtime;
